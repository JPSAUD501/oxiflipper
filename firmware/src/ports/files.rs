// SPDX-License-Identifier: GPL-3.0-only

use core::mem::MaybeUninit;

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use oxiflipper_card::{Files, State};
use oxiflipper_ports::{Card, Clock, Desk};
use oxiflipper_storage::Error;

use super::clock::Ticking;
use crate::card::{Keeper, Socket};

/// Who may ask for files at the same time. Whatever else wants some asks at the desk of one of these, when that is free.
#[expect(dead_code, reason = "no area that is open has work")]
pub struct Desks {
    /// The job of the screen that is on.
    pub front: OwnDesk,
    /// What only listens, beside the screen.
    pub listening: OwnDesk,
    /// What an operation without a screen does.
    pub asked: OwnDesk,
    /// The beacon by which others find this Flipper.
    pub beacon: OwnDesk,
    /// What a command on the cable does.
    pub typed: OwnDesk,
    /// The settings that a card brings.
    pub settings: OwnDesk,
    /// The disk image that a job of the screen has open, for its blocks. One is tidied up while nobody asks it anything,
    /// so it cannot share the desk of that job.
    pub image: OwnDesk,
    /// The app or the script that is open.
    pub guest: OwnDesk,
    /// Who paired by Bluetooth, as other firmwares keep it on the card.
    pub pairings: OwnDesk,
    /// What the device keeps for itself: favorites, the menu, themes, the record of a crash. It is the last one, and never
    /// refused.
    pub device: OwnDesk,
}

const COUNT: usize = 10;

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

/// There is one set of them, and only the first call gets it. They take 2.6 KB, so each is made where it stays.
#[inline(never)]
pub fn desks() -> (Desks, All) {
    let places = defmt::unwrap!(cortex_m::singleton!(
        : [MaybeUninit<Desk>; COUNT] = [const { MaybeUninit::uninit() }; COUNT]
    ));
    let all: All = places.each_mut().map(|place| &*place.write(Desk::new()));
    let [front, listening, asked, beacon, typed, settings, image, guest, pairings, device] = all.map(OwnDesk);
    (Desks { front, listening, asked, beacon, typed, settings, image, guest, pairings, device }, all)
}

/// The card, for who does not ask at a desk. Who saves a file has it until that is whole, and nobody waits for that without
/// an answer: it is in use then. A card that is being prepared is waited for.
pub async fn turn(keeper: &'static Keeper) -> Result<Files<'static, CriticalSectionRawMutex, Socket>, Error> {
    /// As long as anybody waits at a desk, in milliseconds.
    const PATIENCE: u64 = 3_000;
    let clock: &dyn Clock = &Ticking;
    loop {
        if let Some(files) = clock.within(PATIENCE, || keeper.files()).await {
            return Ok(files);
        }
        if keeper.state() != State::Starting {
            return Err(Error::InUse);
        }
    }
}
