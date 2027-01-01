// SPDX-License-Identifier: GPL-3.0-only

//! The beacon by which the person finds this Flipper. They turned it on, on the device, and it goes on with every screen
//! closed, behind the lock and after a restart, until they turn it off.
//!
//! All that this takes is in the store of the device: the finder tag, whose switch it is, and the first keys of a file that
//! has several. Once a minute it goes on to the key whose turn it is and says how the battery is. When the file has more
//! keys than the store, the others come from the card, and without one it goes round those of the store. What reads the
//! files of a person is in `areas/find`, and only there while a screen is about it. Whose turn it is on the radio is with
//! [`Roles`]: the beacon of an app goes first, a phone or a remote has it beside, and while one role ends and another
//! begins it is silent.

use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
};

use oxiflipper_findmy::Battery;
use oxiflipper_ports::{Files, Folder, Silent, Store, finding::KeyRecord};
use oxiflipper_second_core::{BeaconOf, LeftOn};
use oxiflipper_storage::{Error, Stamp};

use crate::platform::roles::Roles;

/// The device has one, for as long as it is on.
pub struct Finder<'a> {
    roles: &'a Roles,
    pub(crate) store: &'a dyn Store,
    pub(crate) left_on: RefCell<LeftOn>,
    battery: Cell<Battery>,
}

impl<'a> Finder<'a> {
    /// Goes on with what the person left on.
    pub fn new(roles: &'a Roles, store: &'a dyn Store) -> Self {
        let left_on = RefCell::new(LeftOn::read(store));
        let finder = Self { roles, store, left_on, battery: Cell::new(Battery::Full) };
        finder.changed();
        finder
    }

    /// After each change: sends what there is to send now, and keeps it.
    pub(crate) fn changed(&self) {
        let mut left_on = self.left_on.borrow_mut();
        self.roles.set_beacon(BeaconOf::Find, left_on.beacon(self.battery.get()));
        if left_on.keep(self.store).is_err() {
            defmt::warn!("there is no room yet to keep the beacon");
        }
    }

    /// Goes on by itself, once a minute. The battery is in percent, and when nobody knows it, nothing says that it is low.
    pub async fn round(&self, date: Stamp, battery: Option<u8>, files: &mut Files<'_>) {
        self.battery.set(Battery::of_percent(battery.unwrap_or(100)));
        let on_card = self.left_on.borrow_mut().go_on(self.store, date);
        if let Some(place) = on_card {
            let mut record = [0; KeyRecord::LENGTH];
            let read: Result<usize, Error> = async {
                let mut file = files.open(Folder::new("apps_data/findmy").path(KeyRecord::FILE)?).await?;
                files.read(&mut file, place.at, &mut record).await
            }
            .await;
            if read.is_ok() {
                self.left_on.borrow_mut().take(place, &record);
            }
        }
        self.changed();
    }

    /// Why nothing goes out, or would not.
    pub fn silent(&self) -> Option<Silent> {
        self.roles.silent(BeaconOf::Find)
    }

    /// The next answer of [`Finder::silent`] that is not `known`, for the screen that shows it.
    pub async fn silence(&self, known: Option<Silent>) -> Option<Silent> {
        poll_fn(|cx| self.roles.poll_silent(cx, BeaconOf::Find, known)).await
    }
}
