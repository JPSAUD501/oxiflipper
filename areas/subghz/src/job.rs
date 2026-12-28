// SPDX-License-Identifier: GPL-3.0-only

//! Does the [`Work`] of the area over the ports of the device.
//!
//! - `air` is what uses the radio, and the look into a recording, which is the same with a file for an ear. What sends is
//!   in a crate of its own, because a script does that too.
//! - `follow` gives what comes to a command, and keeps nothing.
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
    Brand, Changes, Fault, Finding, Found, Given, Gives, Held, Learning, ListEdit, Listening, Model, Numbers, Recipe,
    Recording, Remembers, Repeating, Sending, Setting, Watching, What, Work, Wrong,
};

/// Does the work only where `$is_here` is so, which is known when a part is built, and gives what it gave. An `if` around an
/// `await` would leave the code of what it waits for in every part.
macro_rules! only {
    ($is_here:expr, $work:expr) => {{
        let mut work = core::pin::pin!($work);
        core::future::poll_fn(|cx| {
            if const { $is_here } { work.as_mut().poll(cx).map(Some) } else { core::task::Poll::Ready(None) }
        })
        .await
    }};
}

mod air;
mod card;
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

pub use parts::*;
use settle::Called;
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

/// A work that goes on, with all that it was lent.
struct Doing<'w, 't, P> {
    tools: Tools<'t, P>,
    held: &'w mut Held,
    stop: &'w Stop,
    tell: &'w Tell<'w, Found>,
}

type Done = Result<Result<(), Trouble>, Stopped>;

impl<P: Permit> Doing<'_, '_, P> {
    async fn listen<const SETTLES: bool>(&mut self, how: &Listening) -> Done {
        let Self { tools: Tools { files, clock, radio, gps, cipher, codes, ears, .. }, held, stop, tell } = self;
        let heard = stop
            .race(|| air::listen::<SETTLES>(how, files, *clock, *radio, *gps, *cipher, *codes, *ears, held, tell))
            .await;
        heard.map(|heard| heard.map(|_| ()))
    }

    /// Until one comes, which it opens.
    async fn catch(&mut self, how: &Listening) -> Done {
        let Self { tools: Tools { files, clock, radio, gps, cipher, codes, ears, .. }, held, stop, tell } = self;
        let caught = async || {
            // `catch_to` does it like this too, so the part has it once.
            let heard =
                apart(|| air::listen::<false>(how, files, *clock, *radio, *gps, *cipher, *codes, *ears, held, tell));
            let at = heard.await?;
            match at {
                Some(at) => card::open_heard(at, files, *cipher, *codes, ears.again(), held, tell).await,
                None => Ok(()),
            }
        };
        stop.race(caught).await
    }

    async fn catch_to(&mut self, path: &str, how: &Listening) -> Done {
        let stop = self.stop;
        // It takes one thing with it and not eleven: with so many, what it waits for is on the stack twice.
        let caught = stop.race(|| {
            let Self { tools: Tools { files, clock, radio, gps, cipher, codes, ears, .. }, held, tell, .. } =
                &mut *self;
            air::catch_to(path, how, files, *clock, *radio, *gps, *cipher, *codes, *ears, held, tell)
        });
        let caught = caught.await;
        card::finish(caught).await
    }

    async fn keep_from(&mut self, to: &str, from: &str, which: u8) -> Done {
        let Self { tools: Tools { files, cipher, codes, ears, .. }, held, stop, tell } = self;
        card::finish(stop.race(|| air::keep_from(to, from, which, files, *cipher, *codes, *ears, held, tell)).await)
            .await
    }

    async fn settle(&mut self, saves_all: bool) -> Done {
        let stop = self.stop;
        // One thing, as in `catch_to`.
        let settled = stop.race(|| {
            let Self { tools: Tools { files, clock, names, cipher, codes, ears, .. }, held, tell, .. } = &mut *self;
            let called = Called { names: *names, clock: *clock };
            settle::settle(saves_all, called, files, *cipher, *codes, ears.again(), held, tell)
        });
        settled.await
    }

    async fn recall(&mut self) -> Done {
        let Self { tools: Tools { files, codes, ears, .. }, held, stop, tell } = self;
        stop.race(async || {
            // It is known before anybody listens. A file that does not open says nothing of it, and stops nothing.
            if let Ok(Some(first)) = card::first(files).await {
                tell.fact(Found::First(first)).await;
            }
            log::recall(files, *codes, ears.again(), held, tell).await
        })
        .await
    }

    async fn start_over(&mut self) -> Done {
        let Self { tools: Tools { files, .. }, held, stop, .. } = self;
        stop.race(|| log::start_over(files, held)).await
    }

    async fn remove(&mut self, at: u8) -> Done {
        let Self { tools: Tools { files, .. }, held, stop, tell } = self;
        stop.race(|| settle::remove(at, files, held, tell)).await.map(Ok)
    }

    async fn look_back(&mut self) -> Done {
        let Self { tools: Tools { files, .. }, stop, tell, .. } = self;
        stop.race(|| log::look_back(files, tell)).await
    }

    async fn find(&mut self, how: &Finding) -> Done {
        let Self { tools: Tools { files, clock, radio, codes, .. }, stop, tell, .. } = self;
        stop.race(|| find::find(how, files, *clock, *radio, *codes, tell)).await
    }

    async fn repeat(&mut self, how: &Repeating) -> Done {
        let Self { tools: Tools { files, clock, radio, cipher, codes, permit, .. }, held, stop, tell } = self;
        Ok(repeat::repeat(how, files, *clock, *radio, *cipher, *codes, *permit, held, stop, tell).await)
    }

    async fn watch(&mut self, how: &Watching) -> Done {
        let Self { tools: Tools { clock, radio, gps, .. }, held, stop, tell } = self;
        stop.race(|| sky::watch(how, *clock, *radio, *gps, held, tell)).await
    }

    /// The same for a program, which also hears what else the radio needs.
    async fn say_all(&mut self, how: &Watching) -> Done {
        let Self { tools: Tools { files, radio, cipher, codes, .. }, stop, tell, .. } = self;
        let first = async || {
            tell.fact(Found::Region(radio.region())).await;
            tell.fact(Found::Tables(secrets::tables(files, *cipher, *codes).await)).await;
        };
        stop.race(first).await?;
        self.watch(how).await
    }

    async fn record(&mut self, how: &Recording, path: &str, seconds: Option<u32>) -> Done {
        let Self { tools: Tools { files, names, clock, radio, codes, .. }, held, stop, tell } = self;
        Ok(air::record(how, path, seconds, *names, files, *clock, *radio, *codes, held, stop, tell).await)
    }

    async fn decode(&mut self, what: &What) -> Done {
        let Self { tools: Tools { files, codes, ears, .. }, held, stop, tell } = self;
        let found = stop.race(|| air::decode(what, None, files, *codes, *ears, held, tell)).await;
        found.map(|found| found.map(|_| ()))
    }

    async fn decode_and_open(&mut self, what: &What, which: Option<u8>) -> Done {
        let Self { tools: Tools { files, cipher, codes, ears, .. }, held, stop, tell } = self;
        stop.race(|| air::decode_and_open(what, which, files, *cipher, *codes, *ears, held, tell))
            .await
            .map(|found| found.map(|_| ()))
    }

    async fn send_heard(&mut self, how: &Sending, at: u8) -> Done {
        let Self { tools: Tools { files, radio, cipher, codes, ears, permit, change, .. }, held, stop, tell } = self;
        Ok(air::send_heard(how, at, *change, files, *radio, *cipher, *codes, ears.again(), *permit, held, stop, tell)
            .await)
    }

    async fn send_file(&mut self, how: &Sending) -> Done {
        let Self { tools: Tools { files, radio, cipher, codes, permit, change, .. }, stop, tell, .. } = self;
        Ok(air::send_file(how, *change, files, *radio, *cipher, *codes, *permit, stop, tell).await)
    }

    async fn learn(&mut self, how: &Learning) -> Done {
        let Self { tools: Tools { files, clock, radio, cipher, codes, .. }, held, stop, tell } = self;
        stop.race(|| teach::learn(how, files, *clock, *radio, *cipher, *codes, held, tell)).await
    }

    async fn look_for_others(&mut self, maker: &str, path: &str) -> Done {
        let Self { tools: Tools { files, cipher, codes, .. }, stop, tell, .. } = self;
        stop.race(|| teach::others(maker, path, files, *cipher, *codes, tell)).await
    }

    async fn open_heard(&mut self, at: u8) -> Done {
        let Self { tools: Tools { files, cipher, codes, ears, .. }, held, stop, tell } = self;
        stop.race(|| card::open_heard(at, files, *cipher, *codes, ears.again(), held, tell)).await
    }

    async fn open_file(&mut self, what: &What) -> Done {
        let Self { tools: Tools { files, cipher, codes, .. }, stop, tell, .. } = self;
        stop.race(|| card::open_file(path_of(what).unwrap_or_default(), files, *cipher, *codes, tell)).await
    }

    /// The same where it may also be the file of a sensor or of a page.
    async fn open_any(&mut self, what: &What) -> Done {
        let Self { tools: Tools { files, cipher, codes, .. }, stop, tell, .. } = self;
        stop.race(|| card::open_any(path_of(what).unwrap_or_default(), files, *cipher, *codes, tell)).await
    }

    async fn roll(&mut self, model: Model, typed: Option<Numbers>) -> Done {
        let Self { tools: Tools { files, cipher, codes, random, .. }, stop, tell, .. } = self;
        stop.race(|| card::roll(model, typed, files, *cipher, *codes, *random, tell)).await
    }

    async fn look_for_names(&mut self, word: &Words, when: Option<Stamp>) -> Done {
        let Self { tools: Tools { files, clock, names, .. }, stop, tell, .. } = self;
        stop.race(|| card::look_for_names(word, when, *names, files, *clock, tell)).await
    }

    async fn check_name(&mut self, name: &str) -> Done {
        let Self { tools: Tools { files, .. }, stop, tell, .. } = self;
        stop.race(|| card::check_name(name, files, tell)).await
    }

    async fn save_heard(&mut self, at: u8, name: &str) -> Done {
        if let Err(trouble) = self.check_name(name).await? {
            return Ok(Err(trouble));
        }
        let Self { tools: Tools { files, ears, .. }, held, stop, .. } = self;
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
        Ok(card::name_draft(name, &mut self.tools.files).await)
    }

    async fn save_new(&mut self, model: Model, numbers: &Numbers, name: &str) -> Done {
        if let Err(trouble) = self.check_name(name).await? {
            return Ok(Err(trouble));
        }
        let Self { tools: Tools { files, cipher, codes, .. }, stop, .. } = self;
        card::finish(stop.race(|| card::save_new(model, numbers, name, files, *cipher, *codes)).await).await
    }

    async fn make(&mut self, path: &str, radio: &Tuned, code: &Code) -> Done {
        let Self { tools: Tools { files, .. }, stop, tell, .. } = self;
        card::finish(stop.race(|| card::make(path, radio, code, files, tell)).await).await
    }

    async fn create(&mut self, path: &Line, model: Model, given: &Given, is_numbered: bool) -> Done {
        let mut to = path.clone();
        let Self { tools: Tools { files, cipher, codes, random, .. }, stop, tell, .. } = self;
        let done = card::finish(
            stop.race(|| card::create(&mut to, model, given, is_numbered, files, *cipher, *codes, *random, tell)).await,
        )
        .await;
        self.look(done, to).await
    }

    async fn change(&mut self, path: &Line, to: &Changes) -> Done {
        let Self { tools: Tools { files, cipher, codes, .. }, stop, .. } = self;
        let done = card::finish(stop.race(|| card::change(path.as_str(), to, files, *cipher, *codes)).await).await;
        self.look(done, path.clone()).await
    }

    /// Says how a file is that was just written. It is there in any case, and at worst somebody has to read it again.
    async fn look(&mut self, done: Done, path: Line) -> Done {
        if let Ok(Ok(())) = done {
            let _ = self.open_file(&What::File(path)).await;
        }
        done
    }

    async fn follow(&mut self, setting: &Setting, gives: Gives) -> Done {
        let Self { tools: Tools { files, clock, radio, cipher, codes, .. }, stop, tell, .. } = self;
        stop.race(|| follow::air(setting, gives, files, *clock, *radio, *cipher, *codes, tell)).await
    }

    async fn follow_file(&mut self, path: &str, gives: Gives) -> Done {
        let Self { tools: Tools { files, cipher, codes, .. }, stop, tell, .. } = self;
        stop.race(|| follow::file(path, gives, files, *cipher, *codes, tell)).await
    }

    async fn look_for_makers(&mut self) -> Done {
        let Self { tools: Tools { files, cipher, codes, .. }, stop, tell, .. } = self;
        let look = async || tell.fact(Found::Makers(secrets::makers(files, *cipher, *codes).await)).await;
        stop.race(look).await.map(Ok)
    }

    async fn look_for_keys(&mut self, brand: Option<Brand>) -> Done {
        let Self { tools: Tools { files, cipher, codes, .. }, stop, tell, .. } = self;
        stop.race(|| secrets::known(brand, files, *cipher, *codes, tell)).await
    }

    async fn encrypt(&mut self, path: &Line, from: &str, start: Option<[u8; 16]>, is_numbered: bool) -> Done {
        let mut to = path.clone();
        let Self { tools: Tools { files, cipher, codes, random, .. }, stop, tell, .. } = self;
        card::finish(
            stop.race(|| secrets::encrypt(from, &mut to, start, is_numbered, files, *cipher, *codes, *random, tell))
                .await,
        )
        .await
    }

    async fn list(&mut self, folder: &str) -> Done {
        let Self { tools: Tools { files, .. }, stop, tell, .. } = self;
        stop.race(|| card::list(folder, files, tell)).await
    }

    async fn read_region(&mut self) -> Done {
        let Self { tools: Tools { radio, .. }, tell, .. } = self;
        let region = radio.region();
        tell.fact(Found::Region(region)).await;
        if let Some(region) = region {
            tell.fact(Found::Waits(sky::waits(&region, *radio))).await;
        }
        Ok(Ok(()))
    }

    async fn read_own(&mut self) -> Done {
        let Self { tools: Tools { files, codes, .. }, stop, tell, .. } = self;
        stop.race(|| card::read_own(files, *codes, tell)).await
    }

    async fn read_lists(&mut self) -> Done {
        let Self { tools: Tools { files, .. }, stop, tell, .. } = self;
        stop.race(|| card::read_lists(files, tell)).await
    }

    async fn change_lists(&mut self, edit: ListEdit) -> Done {
        let Self { tools: Tools { files, .. }, stop, .. } = self;
        match card::finish(stop.race(|| card::change_lists(edit, files)).await).await {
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
async fn secret_of_new(
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    recipe: &Recipe,
) -> Result<Secret, Trouble> {
    let Some(name) = recipe.key else {
        let needs = recipe.protocol.needs();
        return match table(files, cipher, codes, needs).await {
            Secret::None if needs != Needs::Nothing => Err(without(files, Refused::NoTable).await),
            secret => Ok(secret),
        };
    };
    match owner(files, cipher, codes, name).await {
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
