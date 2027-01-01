// SPDX-License-Identifier: GPL-3.0-only

//! What the device keeps on the card for the person: the favorites, the menu, the arrows and the dolphin. The report of a
//! crash goes there too, as soon as there is a card, and what is wrong since the start is said once.
//!
//! The task only waits. To read takes memory of the arena for that long. What changes the card is a [`Piece`], because it is
//! seldom needed and never without a card.

use core::cell::Cell;

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_time::Timer;
use oxiflipper_card::Seen;
use oxiflipper_modules::Refusal;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Card, Files, Keys, NoCipher};
use oxiflipper_services::{
    log::Level,
    record::{Cause, Last},
};
use oxiflipper_shortcuts::{self as shortcuts, Often, Seldom, Table};
use oxiflipper_storage::Error;
use oxiflipper_ui::{App, Arrival, AtHome, Favorites, Guest, Shell};

use super::factory_keys;
use crate::{
    arena::Arena,
    card::Keeper,
    crash,
    kept::Kept,
    log,
    piece::{Piece, load, piece},
    ports::files::OwnDesk,
};

/// What changes the lists and the other files of home.
struct Changes;

struct Job<'j> {
    card: &'j dyn Card,
    errand: Errand<'j>,
}

#[derive(Clone, Copy)]
enum Errand<'j> {
    Lists(Seldom<'j>),
    /// What is known of the last crash goes to the card, if none has it yet. It stays in memory until one does.
    Report,
}

piece!(Changes, "home.piece", owns "crates/shortcuts/src/seldom.rs" "crates/shortcuts/src/crashes.rs");

// SAFETY: it only reads what is on the table. What stays is that the report is written, and the wakers of the card, which are
// of the executor.
unsafe impl Piece for Changes {
    type Job<'j> = Job<'j>;
    type Done = Result<(), Error>;

    async fn perform(Job { card, errand }: Self::Job<'_>) -> Result<(), Error> {
        let files = &mut Files::new(card);
        match errand {
            Errand::Lists(errand) => errand.run(files).await,
            Errand::Report => {
                let Some((record, when)) = crash::waiting() else { return Ok(()) };
                Seldom::Crash(&record, when).run(files).await?;
                crash::is_written();
                Ok(())
            }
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
    table: Table,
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
        : Shared = Shared { table: Table::default(), is_reported: Cell::new(None), has_keys: Cell::new(true) }
    ));
    tasks.spawn(defmt::unwrap!(run(shared, Tools { arena, keeper, desk }, keys)));
    let hang = matches!(crash::waiting(), Some((record, _)) if record.cause == Cause::Hang);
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
    let often = async |errand: Often<'_>| {
        loop {
            if let Some(mut work) = Kept::new(arena, || async { errand.run(&mut Files::new(card)).await }) {
                return work.pinned().await;
            }
            Timer::after_millis(100).await;
        }
    };
    let does = async |errand: Errand<'_>| {
        loop {
            match load::<Changes>(arena, keeper).await {
                Ok(code) => return code.perform(Job { card, errand }).await,
                Err(Refusal::NoRoom) => {}
                // Until its code is repaired nobody reads the files, or what is new would count over what is old.
                Err(_) if matches!(errand, Errand::Lists(Seldom::MovesOld)) => {}
                Err(Refusal::Unread(error)) => return Err(error),
                Err(_) => return Err(Error::NotFound),
            }
            Timer::after_secs(1).await;
        }
    };
    let mut listener = defmt::unwrap!(keeper.listen());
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
        let done = if crash::waiting().is_some() { does(Errand::Report).await } else { Ok(()) };
        if let Err(error) = done {
            log::say!(Level::Error, "home", "the report of the crash is not on the card: {error:?}");
        }
        shared.is_reported.set(Some(done.is_ok()));
    };
    let seldom = async |errand: Seldom<'_>| does(Errand::Lists(errand)).await;
    match shared.table.keep(next, often, seldom, report).await {}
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
