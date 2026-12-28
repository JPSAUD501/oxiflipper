// SPDX-License-Identifier: GPL-3.0-only

//! The one end of the device, whoever asks: the person, an empty battery, nobody at the keys, an update, or an erase. The
//! order and the limits are in `crates/whole`, and here is who has each part.
//!
//! Whoever runs something for longer than a moment has a [`Working`] of [`begin`] meanwhile, and ends it when [`begun`]
//! says so. What is not told of here is cut in the middle.

use core::{cell::Cell, future::pending};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Duration, with_timeout};
use oxiflipper_choices::AFTER_RESET;
use oxiflipper_rescue::{Mode, Notes};
use oxiflipper_services::log::Level;
use oxiflipper_whole::{End, Ending, Kind, Next, Parts, Wiped};

use crate::{
    calendar,
    card::Keeper,
    light, log,
    ports::{
        clock::Ticking,
        store::{Store, table::SETTINGS},
    },
    power, radios,
    restart::restart,
    shared::Shared,
};

static ENDING: Ending<CriticalSectionRawMutex> = Ending::new();

pub type Working = oxiflipper_whole::Working<'static, CriticalSectionRawMutex>;

/// Tells the device to end. For turning off there is also [`power::turn_off`].
pub fn ask(end: End) {
    ENDING.ask(end);
}

/// Something begins that the device has to wait for. None when it already ends.
pub fn begin(kind: Kind) -> Option<Working> {
    ENDING.begin(kind)
}

/// Waits until the device is told to end.
#[expect(dead_code, reason = "no job and no app runs yet")]
pub async fn begun() {
    ENDING.begun().await;
}

/// What the last erase left to say. It is told once.
#[expect(dead_code, reason = "the screen that tells it comes later")]
pub fn wiped() -> Option<Wiped> {
    let wiped = Wiped::read(calendar::kept(Wiped::WORD));
    if wiped.is_some() {
        calendar::keep(Wiped::WORD, 0);
    }
    wiped
}

const _: () = assert!(Wiped::WORD != Notes::WORD);

#[embassy_executor::task]
pub async fn run(store: &'static Store, keeper: &'static Keeper, shared: &'static Shared) {
    let owners = Owners { store, keeper, shared, is_quiet: Cell::new(false) };
    let late = &mut |step| log::say!(Level::Warning, "end", "{step:?} takes too long, so it is left");
    let listen = async {
        power::wants_off().await;
        ask(End::then(Next::Off));
        pending::<()>().await
    };
    let Either::First(next) = select(ENDING.run(&Ticking, &owners, late), listen).await else { return };
    log::say!(Level::Info, "end", "now {next:?}");
    // A restart leaves the lights as they are, and an update would go on under them.
    light::turn_off();
    _ = with_timeout(Duration::from_millis(500), light::went_out()).await;
    let mode = match next {
        Next::Off if owners.is_quiet.get() => {
            power::cut(&shared.bus).await;
            return;
        }
        Next::Off => {
            // With a cable in, whoever still has a radio could go on sending. Only a restart stops that.
            _ = with_timeout(Duration::from_secs(3), power::cut(&shared.bus)).await;
            Mode::Normal
        }
        Next::Again => Mode::Normal,
        Next::Bootloader => Mode::Rom,
        Next::Recovery => Mode::Recovery,
        Next::Updater => Mode::Update,
    };
    restart(mode).await
}

struct Owners {
    store: &'static Store,
    keeper: &'static Keeper,
    shared: &'static Shared,
    /// No radio can still send.
    is_quiet: Cell<bool>,
}

/// The store wants a limit too. The one that counts is shorter, and in `crates/whole`.
const LONG: Duration = Duration::from_secs(10);

impl Parts for Owners {
    async fn write_settings(&self) {
        if !self.store.all_written(LONG).await {
            log::say!(Level::Error, "end", "a setting is not written");
        }
    }

    /// The date stays, and so do the keys, the one-time memory, the radio stack and the option bytes: the store can only
    /// name its own pages, and nothing else here writes to the flash.
    async fn erase_settings(&self, tells: Option<Wiped>) {
        calendar::forget();
        calendar::keep(Wiped::WORD, Wiped::Halfway.word());
        if self.store.clear(LONG).await {
            // A card that still has the settings of another firmware does not bring them again.
            if let Err(why) = self.store.keep(&SETTINGS, AFTER_RESET) {
                log::say!(Level::Error, "end", "the settings of a card can come back: {why:?}");
            }
            self.write_settings().await;
            calendar::keep(Wiped::WORD, tells.map_or(0, Wiped::word));
        }
    }

    async fn release_card(&self) {
        // It says that there is none, or that it broke, and nobody can do anything about that now.
        _ = self.keeper.release().await;
    }

    /// With a cable in, the chips go on when the device is off, and a restart does not reach them.
    async fn rest_radios(&self) {
        let bench = async { radios::rest(&mut *self.shared.bench.take().await) };
        join(bench, self.shared.bluetooth.end()).await;
        self.is_quiet.set(true);
    }
}
