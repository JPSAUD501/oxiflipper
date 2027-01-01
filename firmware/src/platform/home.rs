// SPDX-License-Identifier: GPL-3.0-only

//! What the device keeps on the card for the person: the favorites, the menu, the arrows and the dolphin. The report of a
//! crash goes there too, as soon as there is a card, and what is wrong since the start is said once.

use core::cell::Cell;

use embassy_executor::Spawner;
use embassy_futures::join::join;
use oxiflipper_card::Seen;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Files, Keys, NoCipher};
use oxiflipper_services::{
    log::Level,
    record::{Cause, Last},
};
use oxiflipper_shortcuts::{self as shortcuts, Aside, Table, keep_crash};
use oxiflipper_storage::Error;
use oxiflipper_ui::{App, Arrival, AtHome, Favorites, Guest, Shell};

use super::factory_keys;
use crate::{arena::Arena, card::Keeper, crash, log, placed::once_there_is_room, ports::files::OwnDesk};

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
    tasks.spawn(defmt::unwrap!(run(shared, keeper, desk, keys, arena)));
    let hang = matches!(crash::waiting(), Some((record, _)) if record.cause == Cause::Hang);
    let crash = match crash::last() {
        Some(Last::Crash) if !hang => Some(Why::Broke),
        Some(Last::Crash | Last::Hang) => Some(Why::Hung),
        _ => None,
    };
    let is_other_hardware = identity.make.is_some_and(|make| !TARGETS.contains(&make.target));
    Home { shared, side: shortcuts::Home::default(), guests, crash, is_other_hardware, told: [None; 3] }
}

#[embassy_executor::task]
async fn run(
    shared: &'static Shared,
    keeper: &'static Keeper,
    desk: OwnDesk,
    keys: Keys<'static>,
    arena: &'static Arena,
) {
    join(keep(shared, keeper, desk, arena), look_at_the_keys(shared, keys)).await;
}

impl Aside for Arena {
    async fn within<T, F: Future<Output = T>>(&self, make: impl FnOnce() -> F) -> T {
        once_there_is_room(self, make).await
    }
}

async fn keep(shared: &Shared, keeper: &Keeper, mut desk: OwnDesk, arena: &Arena) {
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
    let report = async |files: &mut Files<'_>| shared.is_reported.set(Some(report(files).await));
    match shared.table.keep(&mut Files::new(desk.card()), arena, next, report).await {}
}

/// Writes what is known of the last crash, if no card has it yet. It stays in memory until one does.
async fn report(files: &mut Files<'_>) -> bool {
    let Some((record, when)) = crash::waiting() else { return true };
    match keep_crash(files, &record, when).await {
        Ok(()) => {
            crash::is_written();
            true
        }
        Err(error) => {
            log::say!(Level::Error, "home", "the report of the crash is not on the card: {error:?}");
            false
        }
    }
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
