// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Beacon;
use oxiflipper_ports::{Beacons, LastingYes, Silent};
use oxiflipper_second_core::BeaconOf;

use crate::platform::{beacon::Finder, roles::Roles};

/// For the keeper of the finder tag. It gives way to [`OfGuest`], and goes on after it.
impl Beacons for Finder<'_> {
    fn send(&self, beacon: &Beacon, _: &LastingYes) {
        self.set(Some(*beacon));
    }

    fn rest(&self) {
        self.set(None);
    }

    fn silent(&self) -> Option<Silent> {
        Finder::silent(self)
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
