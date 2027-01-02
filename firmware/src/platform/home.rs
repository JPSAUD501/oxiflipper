// SPDX-License-Identifier: GPL-3.0-only

//! What the person has at home and is on the card: the favorites, the menu, the arrows and the dolphin. The report of a crash
//! goes there too, as soon as there is a card, and what is wrong since the start is said once.
//!
//! All that is done with these files is in two [pieces](Piece), because none of it is needed without a card: [`Changes`]
//! keeps them and the screens the same, and [`Looks`] reads what the first screen shows. The task only waits.

use core::{cell::Cell, pin::pin};

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_time::{Duration, Timer};
use oxiflipper_app::{Outbox, Tell};
use oxiflipper_area_home::{Found, Work};
use oxiflipper_card::Seen;
use oxiflipper_modules::Refusal;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{
    Card, Files, Keys, NoCipher, Stop,
    mods::{Mods, Shelf},
};
use oxiflipper_services::{
    log::Level,
    record::{Cause, Last},
};
use oxiflipper_shortcuts::{self as shortcuts, Errand, Table};
use oxiflipper_storage::Error;
use oxiflipper_ui::{App, Arrival, AtHome, Ending, Favorites, Guest, Shell, card_code, oxi::ProblemCode};

use super::factory_keys;
use crate::{
    arena::Arena,
    card::Keeper,
    crash,
    kept::Kept,
    log,
    piece::{Loaded, Piece, load, piece},
    ports::files::OwnDesk,
};

/// What keeps the files and the screens the same.
struct Changes;

struct Job<'j> {
    card: &'j dyn Card,
    does: Does<'j>,
}

enum Does<'j> {
    Errand(Errand<'j>),
    /// What is known of the last crash goes to the card, if none has it yet. It stays in memory until one does, and is large,
    /// so it is only looked at here.
    Report,
}

piece!(Changes, "home.piece", owns "crates/shortcuts/src/errands.rs" "crates/shortcuts/src/crashes.rs");

// SAFETY: it only reads what it is given, and leaves numbers, names and the dolphin in it. Nothing else stays but the wakers
// of the card, which are of the executor.
unsafe impl Piece for Changes {
    type Job<'j> = Job<'j>;
    type Done = Result<(), Error>;

    async fn perform(Job { card, does }: Self::Job<'_>) -> Result<(), Error> {
        let files = &mut Files::new(card);
        match does {
            Does::Errand(errand) => errand.run(files).await,
            Does::Report => {
                let Some((record, when)) = crash::waiting() else { return Ok(()) };
                record.tell(&mut |line| log::say!(Level::Error, "crash", "{line}"));
                Errand::Crash(&record, when).run(files).await?;
                crash::is_written();
                Ok(())
            }
        }
    }
}

/// What reads what the first screen shows.
struct Looks;

piece!(Looks, "rows.piece", owns "areas/home/src/look.rs" "areas/home/src/untold.rs");

/// What the first screen wants of the card.
#[derive(Clone, Copy)]
pub struct Look<'j> {
    pub work: &'j Work,
    pub card: &'j dyn Card,
    pub shelf: &'j dyn Shelf,
    /// Whether this device has a screen.
    pub has: &'j dyn Fn(&str) -> bool,
    pub tell: &'j Tell<'j, Found>,
}

/// How many things at once it finds.
const AT_ONCE: usize = 8;

// SAFETY: what the screen hears is its own to keep: names, numbers and icons. Nothing else stays but the wakers of the card and
// of the mods, which are of the executor.
unsafe impl Piece for Looks {
    type Job<'j> = Look<'j>;
    type Done = Result<(), ProblemCode>;

    async fn perform(Look { work, card, shelf, has, tell }: Self::Job<'_>) -> Result<(), ProblemCode> {
        let (mut files, mut mods) = (Files::new(card), Mods::new(shelf));
        let outbox = Outbox::<Found, AT_ONCE>::new();
        let mut put = |found| outbox.put(found);
        let does = pin!(oxiflipper_area_home::run(&mut files, &mut mods, work, has, &mut put));
        outbox.empty_into(tell, does).await
    }
}

/// Reads it as soon as there is room for that. The person goes on meanwhile with what the screen has.
pub async fn look(look: Look<'_>, stop: &Stop, arena: &'static Arena, keeper: &'static Keeper) -> Ending {
    let does = async || match once_loaded::<Looks>(arena, keeper, false).await {
        Ok(code) => code.perform(look).await,
        Err(Refusal::Unread(error)) if error != Error::NotFound => Err(card_code(error)),
        Err(_) => Err(ProblemCode::PartMissing),
    };
    match stop.race(does).await {
        Ok(done) => done.into(),
        Err(_) => Ending::Stopped,
    }
}

/// How long it waits before it asks for room again.
const AGAIN: Duration = Duration::from_millis(500);

/// What goes between the files and the screens is large, and is there for a moment after another card, or after the person
/// changed something.
struct InArena(&'static Arena);

impl shortcuts::Places for InArena {
    type Place<T: Unpin> = Kept<T>;

    fn place<T: Unpin>(&self, make: impl FnOnce() -> T) -> Option<Kept<T>> {
        Kept::new(self.0, make)
    }

    async fn wait(&self) {
        Timer::after(AGAIN).await;
    }
}

/// Waits for room, and with `is_needed` also for a file that is whole.
async fn once_loaded<P: Piece>(
    arena: &'static Arena,
    keeper: &'static Keeper,
    is_needed: bool,
) -> Result<Loaded<P>, Refusal<Error>> {
    loop {
        match load::<P>(arena, keeper).await {
            Err(why) if is_needed || matches!(why, Refusal::NoRoom) => Timer::after(AGAIN).await,
            loaded => return loaded,
        }
    }
}

/// The screens. The area that has them gives them.
pub struct Guests {
    /// Why the device started again, and whether the report is on the card.
    pub crash: fn(Why, bool) -> Arrival,
    /// This firmware is for other hardware.
    pub hardware: &'static dyn Guest,
    /// Some of the keys from the factory are missing.
    pub keys: &'static dyn Guest,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Broke,
    Hung,
}

/// The hardware that this firmware is for. Upstream takes a 0 for it too.
const TARGETS: [u8; 2] = [7, 0];

/// What the task and the screens share.
struct Shared {
    table: Table<InArena>,
    /// Whether the report of a crash is on the card, once that is known.
    is_reported: Cell<Option<bool>>,
    has_keys: Cell<bool>,
}

/// The side of the screens.
pub struct Home {
    shared: &'static Shared,
    side: shortcuts::Home,
    guests: Guests,
    crash: Option<Why>,
    is_other_hardware: bool,
    /// What the person still has to answer, by the numbers of the shell.
    told: [Option<u32>; 3],
}

/// `desk` is the one of the device, which nobody else has. [`crash::tell`] comes before this.
#[inline(never)] // Or whoever starts everything needs the room for this too, all the while.
pub fn start(
    tasks: Spawner,
    keeper: &'static Keeper,
    desk: OwnDesk,
    keys: Keys<'static>,
    identity: &Identity,
    guests: Guests,
    arena: &'static Arena,
) -> Home {
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(
        : Shared = Shared { table: Table::new(InArena(arena)), is_reported: Cell::new(None), has_keys: Cell::new(true) }
    ));
    tasks.spawn(defmt::unwrap!(run(shared, Tools { arena, keeper, desk }, keys)));
    let hang = matches!(crash::waiting(), Some((record, _)) if record.cause() == Cause::Hang);
    let crash = match crash::last() {
        Some(Last::Crash) if !hang => Some(Why::Broke),
        Some(Last::Crash | Last::Hang) => Some(Why::Hung),
        _ => None,
    };
    let is_other_hardware = identity.make.is_some_and(|make| !TARGETS.contains(&make.target));
    Home { shared, side: shortcuts::Home::default(), guests, crash, is_other_hardware, told: [None; 3] }
}

struct Tools {
    arena: &'static Arena,
    keeper: &'static Keeper,
    desk: OwnDesk,
}

#[embassy_executor::task]
async fn run(shared: &'static Shared, tools: Tools, keys: Keys<'static>) {
    join(keep(shared, tools), look_at_the_keys(shared, keys)).await;
}

async fn keep(shared: &Shared, Tools { arena, keeper, mut desk }: Tools) {
    let card = desk.card();
    let perform = async |does: Does<'_>| {
        // Until its code is repaired nobody reads the files, or what is new would count over what is old.
        let is_needed = matches!(does, Does::Errand(Errand::Brings { .. } | Errand::Lists(..)));
        match once_loaded::<Changes>(arena, keeper, is_needed).await {
            Ok(code) => code.perform(Job { card, does }).await,
            Err(Refusal::Unread(error)) => Err(error),
            Err(_) => Err(Error::NotFound),
        }
    };
    let mut listener = keeper.listen();
    let mut had_card = false;
    let next = async || loop {
        let card = match listener.next().await {
            Seen::Ready { serial } => Some(serial),
            // One that starts may be there in a moment, and then nothing is missing.
            Seen::Reading if !had_card => continue,
            Seen::Reading | Seen::Missing | Seen::Bad(_) => None,
        };
        had_card = card.is_some();
        if !had_card && shared.is_reported.get().is_none() {
            shared.is_reported.set(Some(false));
        }
        return card;
    };
    let report = async || {
        let done = if crash::waiting().is_some() { perform(Does::Report).await } else { Ok(()) };
        if let Err(error) = done {
            log::say!(Level::Error, "home", "the report of the crash is not on the card: {error:?}");
        }
        shared.is_reported.set(Some(done.is_ok()));
    };
    match shared.table.keep(next, async |errand: Errand<'_>| perform(Does::Errand(errand)).await, report).await {}
}

async fn look_at_the_keys(shared: &Shared, keys: Keys<'_>) {
    match factory_keys::are_there(keys).await {
        Ok(all) => shared.has_keys.set(all),
        // Nobody knows, so there is nothing to say to the person.
        Err(NoCipher::NoKey | NoCipher::Silent) => log::say!(Level::Warning, "home", "nobody could look at the keys"),
    }
}

impl Home {
    /// For each time that the shell looks at the keys: takes what the card has, and gives it what the person changed. The
    /// error is of something that the card did not take. The lists are then as the card has them.
    pub fn look(&mut self, favorites: &mut Favorites, home: &mut AtHome) -> Option<Error> {
        let trouble = self.side.look(&self.shared.table, favorites, home);
        if let Some(error) = trouble {
            log::say!(Level::Error, "home", "the card did not take or give something: {error:?}");
        }
        trouble
    }

    /// At the same times: says what is wrong since the start, once for each.
    pub fn tell<A: App>(&mut self, shell: &mut Shell<A>) {
        while let Some((number, _)) = shell.reply(|number| self.told.contains(&Some(number))) {
            // There is nothing to do about any of them here.
            self.told.iter_mut().filter(|told| **told == Some(number)).for_each(|told| *told = None);
        }
        // With too many others there each is tried again at the next look.
        if self.is_other_hardware
            && let Ok(number) = shell.come(Arrival::new(self.guests.hardware))
        {
            (self.is_other_hardware, self.told[0]) = (false, Some(number));
        }
        if !self.shared.has_keys.get()
            && let Ok(number) = shell.come(Arrival::new(self.guests.keys))
        {
            self.shared.has_keys.set(true);
            self.told[1] = Some(number);
        }
        if let (Some(why), Some(is_reported)) = (self.crash, self.shared.is_reported.get())
            && let Ok(number) = shell.come((self.guests.crash)(why, is_reported))
        {
            (self.crash, self.told[2]) = (None, Some(number));
        }
    }
}
