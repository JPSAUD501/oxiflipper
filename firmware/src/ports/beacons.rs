// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Beacon;
use oxiflipper_findmy::{PublicKey, Tag};
use oxiflipper_ports::{
    Beacons, LastingYes, Silent, Unkept,
    finding::{Finding, Finds, How, Owner},
};
use oxiflipper_second_core::{BeaconOf, LeftOn};

use crate::platform::{beacon::Finder, roles::Roles};

/// For the area of the finder tag and for the shell. It gives way to [`OfGuest`], and goes on after it.
impl Finding for Finder<'_> {
    fn finds(&self) -> Finds {
        self.left_on.borrow().finds().clone()
    }

    fn silent(&self) -> Option<Silent> {
        Finder::silent(self)
    }

    fn set(&self, how: How) {
        self.left_on.borrow_mut().set(how);
        self.changed();
    }

    fn begin(&self, owner: Owner, _: &LastingYes) {
        self.left_on.borrow_mut().begin(owner);
        self.changed();
    }

    fn end(&self, comes_back: bool) {
        self.left_on.borrow_mut().end(comes_back);
        self.changed();
    }

    fn keep_keys(&self, keys: &[PublicKey]) -> Result<(), Unkept> {
        LeftOn::keep_keys(self.store, keys)
    }

    fn replace(&self, tag: Tag, keys: u32, card: u32) {
        self.left_on.borrow_mut().replace(tag, keys, card);
        self.changed();
    }

    fn agrees(&self, card: u32) {
        self.left_on.borrow_mut().agrees(card);
        self.changed();
    }
}

/// For the app or the script that is open. What it sends ends when this is dropped, and does not come back. One guest is
/// open at a time, so there is one of this.
pub struct OfGuest<'a> {
    roles: &'a Roles,
}

impl<'a> OfGuest<'a> {
    pub const fn new(roles: &'a Roles) -> Self {
        Self { roles }
    }
}

impl Beacons for OfGuest<'_> {
    fn send(&self, beacon: &Beacon, _: &LastingYes) {
        self.roles.set_beacon(BeaconOf::App, Some(*beacon));
    }

    fn rest(&self) {
        self.roles.set_beacon(BeaconOf::App, None);
    }

    fn silent(&self) -> Option<Silent> {
        self.roles.silent(BeaconOf::App)
    }
}

impl Drop for OfGuest<'_> {
    fn drop(&mut self) {
        self.rest();
    }
}
