// SPDX-License-Identifier: GPL-3.0-only

//! What Bluetooth says of the device to others, and where it may keep who paired. Its owner is told when something
//! changes.

use embassy_executor::Spawner;
use oxiflipper_bluetooth::{Address, Name, battery, information};
use oxiflipper_card::State;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::Clock;
use oxiflipper_second_core::{About, Me, Shelf};
use oxiflipper_services::battery::Use;
use oxiflipper_ui::{App, Shell};

use super::roles::Roles;
use crate::{
    arena::Arena,
    beside::beyond,
    bluetooth::{self, Giver},
    card::Keeper,
    ports::{files::OwnDesk, store::Store},
    power,
    shared::Shared,
};

/// The version of `crates/protocol`, which is the one of the apps that people have.
const PROTOCOL: &str = "0.25";

/// The owner of the radio of the second core. There is one, and this may be called once.
#[inline(never)]
pub fn roles(shared: &'static Shared, identity: &Identity, arena: &'static Arena) -> &'static Roles {
    let me = Me {
        address: Address::of_chip(bluetooth::chip()),
        name: Name::new(identity.name().unwrap_or("Flipper")),
        case: identity.case,
    };
    // The apps want four words, and the build knows neither its commit nor its day.
    let software = information::software_revision("00000000", env!("CARGO_PKG_VERSION"), "0", "01-01-1970");
    let about = About { software, protocol: Name::new(PROTOCOL) };
    beyond!(Roles, arena).write(Roles::new(shared.bluetooth, &shared.random, about, me))
}

pub fn start(
    tasks: Spawner,
    shared: &'static Shared,
    roles: &'static Roles,
    store: &'static Store,
    desk: OwnDesk,
    clock: &'static dyn Clock,
) {
    let giver = defmt::unwrap!(shared.bluetooth.giver());
    tasks.spawn(defmt::unwrap!(run(roles, giver, store, desk, clock)));
}

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
async fn run(roles: &'static Roles, giver: Giver, store: &'static Store, mut desk: OwnDesk, clock: &'static dyn Clock) {
    roles.run(giver, Shelf::new(store, desk.card()), &|| clock.date()).await
}

/// What its owner was told last.
pub struct Presence {
    roles: &'static Roles,
    keeper: &'static Keeper,
    has_phones: bool,
    card: Option<State>,
    battery: Option<(u8, u8)>,
}

impl Presence {
    pub const fn new(roles: &'static Roles, keeper: &'static Keeper) -> Self {
        Self { roles, keeper, has_phones: false, card: None, battery: None }
    }

    /// For each time that the shell did something.
    pub fn look<A: App>(&mut self, shell: &Shell<A>) {
        let has_phones = shell.settings.connection.bluetooth;
        if has_phones != self.has_phones {
            self.has_phones = has_phones;
            self.roles.set_phones(has_phones);
        }
        // Nobody gets in with a card of their own while the device is locked.
        let card = Some(self.keeper.state()).filter(|card| matches!(card, State::Ready { .. }) && !shell.is_locked());
        if card != self.card {
            self.card = card;
            self.roles.set_card(card.is_some());
        }
        let known = power::known();
        let battery =
            known.battery.map(|(reading, does)| (reading.level, battery::state(does == Use::Charging, known.is_low)));
        if let Some((level, state)) = battery
            && battery != self.battery
        {
            self.battery = battery;
            self.roles.set_battery(level, state);
        }
    }
}
