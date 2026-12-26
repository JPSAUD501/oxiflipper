// SPDX-License-Identifier: GPL-3.0-only

use core::mem::MaybeUninit;

use oxiflipper_ports::{Card, Desk};

/// Who may ask for files at the same time. Whatever else wants some asks at the desk of one of these, when that is free.
pub struct Desks {
    /// The job of the screen that is on.
    pub front: OwnDesk,
    /// What only listens, beside the screen.
    pub listening: OwnDesk,
    /// What an operation without a screen does.
    pub asked: OwnDesk,
    /// The beacon by which others find this Flipper.
    pub beacon: OwnDesk,
    /// The app or the script that is open.
    pub guest: OwnDesk,
    /// What the device keeps for itself: favorites, the menu, themes, the record of a crash.
    pub device: OwnDesk,
    /// The disk image that a job of the screen has open, for its blocks. One is tidied up while nobody asks it anything,
    /// so it cannot share the desk of that job.
    pub image: OwnDesk,
}

const COUNT: usize = 7;

/// The desks as the one who answers sees them.
pub type All = [&'static Desk; COUNT];

/// A desk holds one question at a time, so it is of one user, and only lends the way to the files to one job after the
/// other.
pub struct OwnDesk(&'static Desk);

impl OwnDesk {
    pub fn card(&mut self) -> &dyn Card {
        self.0
    }
}

/// There is one set of them, and only the first call gets it. They take 5.3 KB, so each is made where it stays.
#[inline(never)]
pub fn desks() -> (Desks, All) {
    let places = defmt::unwrap!(cortex_m::singleton!(
        : [MaybeUninit<Desk>; COUNT] = [const { MaybeUninit::uninit() }; COUNT]
    ));
    let all: All = places.each_mut().map(|place| &*place.write(Desk::new()));
    let [front, listening, asked, beacon, guest, device, image] = all.map(OwnDesk);
    (Desks { front, listening, asked, beacon, guest, device, image }, all)
}
