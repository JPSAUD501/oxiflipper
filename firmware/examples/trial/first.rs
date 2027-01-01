// SPDX-License-Identifier: GPL-3.0-only

//! The interface of the firmware for a trial that has no jobs, made as `start.rs` makes it: before any task runs, and
//! what is large beside the second core. Made in a task, the shell needs twice the stack that a trial has.

use oxiflipper_choices::Choices;
use oxiflipper_design::Text;
use oxiflipper_parts::identity::{Identity, Region};
use oxiflipper_ui::Shell;

use crate::{
    areas::App,
    arena::Arena,
    beside::{beside, beyond},
    board,
    card::{self, Keeper},
    interface::{self, Around},
    made,
    platform::{
        chosen::Keepers,
        jobs::Foreman,
        presence,
        region::Country,
        rooms::Slot,
        theme::{self, Wardrobe},
    },
    ports::store::Store,
    rooms::{Rooms, Shelves},
    shared::Shared,
};

pub struct First {
    pub keeper: &'static Keeper,
    #[allow(dead_code, reason = "not every trial has something there")]
    pub arena: &'static Arena,
    store: &'static Store,
    shelves: &'static Shelves,
    shell: &'static mut Shell<App>,
}

// SAFETY: it is made before any task runs, and only the first task gets it. So all of it is used from their one interrupt.
unsafe impl Send for First {}

/// Once, before the tasks.
#[inline(never)]
pub fn make(card: board::Card, shared: &'static Shared) -> First {
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let keeper = keeper(card, shared, arena);
    let store = store(shared, arena);
    let shelves = Shelves::start(arena, &made::MANIFEST);
    let begun = App::begin(Rooms(shelves));
    let place = defmt::unwrap!(beside!(Shell<App>, arena));
    let shell = cortex_m::interrupt::free(|_| interface::shell(place, begun, store));
    First { keeper, arena, store, shelves, shell }
}

/// Whom the interface tells what the person does. Nobody does a job or gets a theme, and nothing is written.
#[inline(never)]
pub fn around(first: First, shared: &'static Shared, identity: &Identity) -> Around {
    let First { keeper, arena, store, shelves, shell } = first;
    Around {
        shell,
        foreman: defmt::unwrap!(cortex_m::singleton!(: Foreman = Foreman::new())),
        settings: Keepers { store, choices: choices(store), country: country(identity.region) },
        keeper,
        roles: presence::roles(shared, identity, arena),
        shelves,
        slot: Slot::new(keeper),
        wardrobe: defmt::unwrap!(cortex_m::singleton!(: Wardrobe = theme::wardrobe(Text::default()))),
    }
}

#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static Keeper {
    defmt::unwrap!(beyond!(Keeper, arena)).write(card::keeper(card.detect, shared))
}

#[inline(never)]
fn store(shared: &'static Shared, arena: &'static Arena) -> &'static Store {
    defmt::unwrap!(beyond!(Store, arena)).write(Store::new(&shared.flash, &shared.second_core))
}

#[inline(never)]
fn choices(store: &'static Store) -> &'static Choices {
    defmt::unwrap!(cortex_m::singleton!(: Choices = Choices::new(store)))
}

#[inline(never)]
fn country(factory: Option<Region>) -> &'static Country {
    defmt::unwrap!(cortex_m::singleton!(: Country = Country::new(factory)))
}
