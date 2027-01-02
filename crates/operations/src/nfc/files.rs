// SPDX-License-Identifier: GPL-3.0-only

//! The commands that ask a card what it is, put one in a file, and act as the one in a file.
//!
//! What they do with a card is far larger than what they say about it, and there is no memory for both at once. So they
//! take turns: a command that wants something done leaves its [`CardDesk`] behind, with all that it knows, and it is
//! brought again once that is over. Meanwhile [`CardDesk::work`] answers for it, and lets the person stop it.

use core::cell::{Cell, RefCell};
use core::future::poll_fn;
use core::task::{Context, Poll};

use embassy_futures::select::select;
use oxiflipper_app::{Hears, Progress, Tell};
use oxiflipper_area_nfc::As;
use oxiflipper_area_nfc::{
    self as area, Found as Its, Held, Method, Risk, Room, Secret, Source, Speaks, Unlocked, Wants, Work,
    parts::typed::Typed,
};
use oxiflipper_console::{Effect, Wrong};
use oxiflipper_design::Line;
use oxiflipper_device::{
    Moment,
    nfc::{self as commands, CardKey, CardTrouble, Kind, NfcCommands, NotLoaded, Place, Run, Work as Asked},
};
use oxiflipper_nfc::{Protocol, Scan};
use oxiflipper_ports::{Card, Clock, Files, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, Language, Permit, Work as _};

use super::{NOT_HERE, Sees, moment};
use crate::{
    Calls,
    taking::{Jobs, Taking},
};

/// The most kinds that a card is at once.
const MOST_KINDS: usize = 8;

/// What stays of such a command while something is done for it.
#[derive(Default)]
pub struct CardDesk {
    held: Held,
    run: Option<Run>,
    wants: RefCell<Option<Wish>>,
    found: Findings,
    stage: Cell<Stage>,
}

struct Wish {
    work: Work,
    /// Who can do it.
    typed: Typed,
    since: u64,
}

/// What goes on for the command.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    /// Nothing that comes to an end by itself.
    #[default]
    Free,
    Scans,
    Reads(Option<Secret>),
    /// Whether a password is needed at all.
    Prepares,
    Unlocks,
    Saves,
    Opens,
}

/// What the last work found, as far as these commands care.
#[derive(Default)]
struct Found {
    kinds: [Option<Kind>; MOST_KINDS],
    card: Option<area::Kind>,
    /// What the card is told when it is known that it wants that.
    ready: Option<(Secret, Risk)>,
    unlocked: Option<Unlocked>,
    /// How far a scan is, when another part goes on with it. Without a card it begins again.
    scanned: Option<Option<Speaks>>,
    room: Option<Room>,
    is_saved: bool,
    sees: Sees,
    ending: Option<Ending>,
}

/// One work for such a command.
pub struct CardWork<'w> {
    pub work: &'w Work,
    pub permit: Option<&'w Permit>,
    pub held: &'w mut Held,
    pub stop: &'w Stop,
    pub found: &'w Findings,
}

/// Hears what such a work finds.
#[derive(Default)]
pub struct Findings(RefCell<Found>);

impl Findings {
    pub fn tell(&self) -> Tell<'_, Its> {
        Tell::new(self)
    }
}

impl Hears<Its> for Findings {
    fn poll_fact(&self, _: &mut Context<'_>, fact: &mut Option<Its>) -> Poll<()> {
        let found = &mut *self.0.borrow_mut();
        match fact.take() {
            Some(Its::Card(card)) => found.card = Some(card.kind),
            Some(Its::Speaks(speaks)) => found.kinds = kinds_of(&speaks.scan),
            Some(Its::Scanned(scanned)) => found.scanned = Some(scanned),
            Some(Its::Prepared { secret, risk }) => found.ready = Some((secret, risk)),
            Some(Its::Unlocked(unlocked)) => found.unlocked = Some(unlocked),
            Some(Its::Room(room)) => found.room = Some(room),
            Some(Its::Saved { .. }) => found.is_saved = true,
            Some(other) => found.sees = Sees::of(&other).unwrap_or(found.sees),
            None => {}
        }
        Poll::Ready(())
    }

    fn progress(&self, _: Progress) {
        self.0.borrow_mut().sees = Sees::It;
    }
}

impl CardDesk {
    /// Who can do what the command wants. There is none when it wants nothing.
    pub fn wants(&self) -> Option<Typed> {
        self.wants.borrow().as_ref().map(|wish| wish.typed)
    }

    /// Lets that be done, with the code of who can, and answers for the command until it is over.
    pub async fn work<E>(
        &mut self,
        calls: &Calls,
        clock: &dyn Clock,
        does: impl AsyncFnOnce(CardWork<'_>) -> Result<Ending, E>,
    ) -> Result<(), E> {
        let Self { held, run, wants, found, .. } = self;
        let Some(Wish { work, since, .. }) = wants.take() else { return Ok(()) };
        // The card gets all of its time, however long the code took to come.
        let late = clock.now().saturating_sub(since);
        let until = run.as_ref().and_then(Run::until).map(|until| until + late);
        let permit = if work.effect() > Effect::Listens { calls.turns.permit.take() } else { None };
        let stop = Stop::new();
        let one = CardWork { work: &work, permit: permit.as_ref(), held, stop: &stop, found };
        let done = calls.hold(until, &stop, does(one)).await;
        if let Some(permit) = permit {
            calls.turns.permit.set(Some(permit));
        }
        found.0.borrow_mut().ending = Some(done?);
        Ok(())
    }
}

/// What these commands get from the device.
pub struct NfcFileDrivers<'d> {
    pub card: &'d dyn Card,
    pub clock: &'d dyn Clock,
    pub desk: &'d mut CardDesk,
}

/// Answers with them until one wants something done, and goes on with it when it comes again with the same desk.
pub async fn serve_nfc_files(calls: &Calls, NfcFileDrivers { card, clock, desk }: NfcFileDrivers<'_>) {
    let CardDesk { held, run, wants, found, stage } = desk;
    let failure = Failure::default();
    let door = Door { card, clock, held, wants, found, stage, failure: &failure };
    let mut commands = Taking::new(&failure, NfcCommands::<_, commands::WithFiles>::new(door));
    let mut read = run.take().ok_or(Wrong::Unknown);
    let leaves = poll_fn(|_| if wants.borrow().is_some() { Poll::Ready(()) } else { Poll::Pending });
    select(calls.meeting.go_on(&mut commands, &mut read), leaves).await;
    *run = read.ok();
}

/// Why something was not done, where the command has no word for it. Nothing goes on beside these commands.
#[derive(Default)]
struct Failure(Cell<Option<ProblemCode>>);

impl Failure {
    fn say(&self, ending: Ending) {
        if let Ending::Failed(code) = ending {
            self.0.set(Some(code));
        }
    }
}

impl Jobs for Failure {
    fn take_failure(&self) -> Option<ProblemCode> {
        self.0.take()
    }

    async fn finish(&self) {}

    fn pass_over(&self) {}
}

/// The antenna for these commands. What they ask of it is only put on the desk.
struct Door<'s> {
    card: &'s dyn Card,
    clock: &'s dyn Clock,
    held: &'s Held,
    wants: &'s RefCell<Option<Wish>>,
    found: &'s Findings,
    stage: &'s Cell<Stage>,
    failure: &'s Failure,
}

impl Door<'_> {
    fn go_on(&self, stage: Stage, work: Work) {
        self.stage.set(stage);
        match Typed::of(&work, self.held) {
            Some(typed) => _ = self.wants.replace(Some(Wish { work, typed, since: self.clock.now() })),
            None => self.failure.say(NOT_HERE),
        }
    }

    /// The path fits, or there is no such file.
    fn go_on_with(&self, stage: Stage, path: &str, work: impl FnOnce(Line) -> Work) {
        match Line::whole(path) {
            Some(path) => self.go_on(stage, work(path)),
            None => {
                self.stage.set(stage);
                self.found.0.borrow_mut().ending = Some(Ending::Failed(ProblemCode::NotFound));
            }
        }
    }

    /// The work did all that it was there for. Says how that was when there is nothing more to do.
    fn is_over(&self) -> Option<Result<(), CardTrouble>> {
        let (ready, unlocked, scanned) = {
            let mut found = self.found.0.borrow_mut();
            (found.ready.take(), found.unlocked.take(), found.scanned.take())
        };
        match self.stage.get() {
            Stage::Scans if let Some(scanned) = scanned => {
                self.go_on(Stage::Scans, Work::Scan { seconds: 0, scanned });
                None
            }
            Stage::Reads(Some(secret)) => {
                self.go_on(Stage::Prepares, Work::Prepare { method: Method::Typed(secret), of: Wants::Hand });
                None
            }
            Stage::Prepares | Stage::Unlocks if let Some(unlocked) = unlocked => Some(match unlocked {
                Unlocked::All { .. } | Unlocked::Some { .. } | Unlocked::Shown(_) | Unlocked::Already => Ok(()),
                // Nothing of such a card is behind a password, so all of it was read.
                Unlocked::NoPassword if self.stage.get() == Stage::Prepares => Ok(()),
                Unlocked::Wrong | Unlocked::NoPassword => Err(CardTrouble::Refused),
                Unlocked::Nobody => Err(CardTrouble::NotPresent),
                Unlocked::Another | Unlocked::Risky => Err(CardTrouble::Protocol),
            }),
            Stage::Prepares => {
                let (secret, risk) = ready?;
                self.go_on(Stage::Unlocks, Work::Unlock { secret, risk, of: Wants::Hand, path: None });
                None
            }
            Stage::Saves if !self.found.0.borrow().is_saved => Some(Err(CardTrouble::Protocol)),
            Stage::Scans | Stage::Reads(None) | Stage::Saves | Stage::Opens => Some(Ok(())),
            Stage::Free | Stage::Unlocks => None,
        }
    }
}

impl commands::Nfc for Door<'_> {
    /// Who has it says so when the command asks for it.
    fn is_busy(&self) -> bool {
        false
    }

    async fn start(&mut self, work: Asked<'_>) {
        match work {
            Asked::Scan => {
                self.found.0.take();
                self.go_on(Stage::Scans, Work::Scan { seconds: 0, scanned: None });
            }
            Asked::Dump(kind, key) => {
                self.found.0.take();
                // All of another card is read without one.
                let key = key.filter(|_| matches!(kind, Kind::Ultralight | Kind::Slix | Kind::Felica));
                let secret = key.map(|key| match key {
                    CardKey::Password(password) => Secret::Password(password),
                    CardKey::Des(key) => Secret::Key(key),
                });
                self.go_on(Stage::Reads(secret), Work::read(ways_of(kind)));
            }
            Asked::Save(path) => {
                self.go_on_with(Stage::Saves, path, |path| Work::Store { path, new: None, is_numbered: false });
            }
            Asked::Open(path) => self.go_on_with(Stage::Opens, path, |path| Work::Open { path }),
            Asked::Emulate(path) => self.go_on_with(Stage::Free, path, |path| {
                // What a reader writes to it gets into that file.
                Work::Use { of: Source::File(path), language: Language::English, seconds: 0 }
            }),
            _ => self.failure.say(NOT_HERE),
        }
    }

    fn ended(&mut self) -> Option<Result<(), CardTrouble>> {
        let ending = self.found.0.borrow_mut().ending.take()?;
        match ending {
            Ending::Done => self.is_over(),
            // It was late, and the command sees that by itself.
            Ending::Stopped => None,
            // The command says what is wrong with a file that it opens.
            Ending::Failed(code) if self.stage.get() == Stage::Opens => {
                let mut found = self.found.0.borrow_mut();
                (found.card, found.ending) = (None, Some(Ending::Failed(code)));
                Some(Ok(()))
            }
            Ending::Failed(_) => {
                self.failure.say(ending);
                None
            }
        }
    }

    fn why_late(&self) -> CardTrouble {
        if self.stage.get() == Stage::Scans { CardTrouble::Timeout } else { self.found.0.borrow().sees.trouble() }
    }

    async fn stop(&mut self) {
        self.stage.set(Stage::Free);
        self.wants.take();
    }

    fn found(&self, number: usize) -> Option<Kind> {
        *self.found.0.borrow().kinds.get(number)?
    }

    fn time(&self) -> Moment {
        moment(self.clock)
    }

    async fn place(&mut self, path: &str) -> Place {
        self.found.0.borrow_mut().room = None;
        let ending = area::typed_room(path, Files::new(self.card), &self.found.tell()).await;
        self.failure.say(ending);
        match self.found.0.borrow().room {
            Some(Room::Free) => Place::Free,
            Some(Room::Taken) => Place::Taken,
            _ => Place::NoFolder,
        }
    }

    fn opened(&self) -> Result<Kind, NotLoaded> {
        let found = self.found.0.borrow();
        match (found.ending, found.card) {
            (Some(Ending::Failed(ProblemCode::NotFound | ProblemCode::NoCard)), _) => Err(NotLoaded::NoFile),
            (None, Some(card)) => kind_in_file(card).ok_or(NotLoaded::BadFile),
            _ => Err(NotLoaded::BadFile),
        }
    }
}

/// What can read a card, the one that says the most first.
fn kinds_of(scan: &Scan) -> [Option<Kind>; MOST_KINDS] {
    let mut kinds = [None; MOST_KINDS];
    for kind in scan.found().map(kind_of) {
        if !kinds.contains(&Some(kind))
            && let Some(place) = kinds.iter_mut().find(|place| place.is_none())
        {
            *place = Some(kind);
        }
    }
    kinds
}

/// What a card is for a command. Those that this firmware does not read are what they stand on.
const fn kind_of(protocol: Protocol) -> Kind {
    match protocol {
        Protocol::Iso14443_3a | Protocol::Classic => Kind::Iso14443_3a,
        Protocol::Iso14443_3b => Kind::Iso14443_3b,
        Protocol::Iso14443_4a | Protocol::Plus => Kind::Iso14443_4a,
        Protocol::Iso14443_4b => Kind::Iso14443_4b,
        Protocol::Iso15693_3 => Kind::Iso15693_3,
        Protocol::Felica => Kind::Felica,
        Protocol::Ultralight => Kind::Ultralight,
        Protocol::Desfire => Kind::Desfire,
        Protocol::Slix => Kind::Slix,
        Protocol::St25tb => Kind::St25tb,
        Protocol::Ntag4xx => Kind::Ntag4xx,
        Protocol::Type4 => Kind::Type4,
        Protocol::Emv => Kind::Emv,
    }
}

const fn ways_of(kind: Kind) -> As {
    match kind {
        Kind::Iso14443_3a => As::A,
        Kind::Iso14443_3b => As::B,
        Kind::Iso14443_4a => As::BlocksA,
        Kind::Iso14443_4b => As::BlocksB,
        Kind::Iso15693_3 => As::V,
        Kind::Felica => As::Felica,
        Kind::Ultralight => As::Ultralight,
        Kind::Desfire => As::Desfire,
        Kind::Slix => As::Slix,
        Kind::St25tb => As::St25tb,
        Kind::Ntag4xx => As::Ntag4xx,
        Kind::Type4 => As::Type4,
        Kind::Emv => As::Bank,
    }
}

/// What the card of a file is for a command. None is for one that the device cannot be.
const fn kind_in_file(kind: area::Kind) -> Option<Kind> {
    Some(match kind {
        area::Kind::Classic(_) => return None,
        area::Kind::Plus(_) | area::Kind::A { has_blocks: true } => Kind::Iso14443_4a,
        area::Kind::A { has_blocks: false } => Kind::Iso14443_3a,
        area::Kind::B { has_blocks: true } => Kind::Iso14443_4b,
        area::Kind::B { has_blocks: false } => Kind::Iso14443_3b,
        area::Kind::V => Kind::Iso15693_3,
        area::Kind::Ultralight { .. } => Kind::Ultralight,
        area::Kind::Ntag4xx(_) => Kind::Ntag4xx,
        area::Kind::Desfire { .. } => Kind::Desfire,
        area::Kind::Slix(_) => Kind::Slix,
        area::Kind::Felica(_) => Kind::Felica,
        area::Kind::St25tb(_) => Kind::St25tb,
        area::Kind::Type4 => Kind::Type4,
        area::Kind::Bank => Kind::Emv,
    })
}
