// SPDX-License-Identifier: GPL-3.0-only

//! Whether something is in the trash of the card, which the shell wants to know of each one. Whoever reads each card anyway
//! looks for it: the interface asking for itself would keep the memory for that from the start on.

use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_ports::{Files, Path};
use oxiflipper_storage::Error;
use oxiflipper_trash::FOLDER;

/// Which card it is about, and whether something is in its trash.
static FOUND: Signal<CriticalSectionRawMutex, (u32, bool)> = Signal::new();

/// The shell does not hear of a card before this is over.
pub async fn look(serial: u32, files: &mut Files<'_>) {
    let Ok(folder) = Path::named(FOLDER) else { return tell(serial, false) };
    let found = loop {
        match files.stat(folder).await {
            // Somebody saves something long.
            Err(Error::InUse) => Timer::after_secs(1).await,
            found => break found,
        }
    };
    tell(serial, found.is_ok());
}

pub fn tell(serial: u32, has_trash: bool) {
    FOUND.signal((serial, has_trash));
}

pub async fn news() -> (u32, bool) {
    FOUND.wait().await
}

/// The card that this was about is out, and may come back.
pub fn forget() {
    FOUND.reset();
}
