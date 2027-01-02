// SPDX-License-Identifier: GPL-3.0-only

//! What goes on once a minute whatever is on the display: the beacon by which the person finds the device.

use embassy_time::{Duration, Ticker};
use oxiflipper_ports::{Battery as _, Clock as _, Files};

use super::beacon::Finder;
use crate::ports::{battery, clock::Ticking, files::OwnDesk};

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(finder: &'static Finder<'static>, mut desk: OwnDesk) {
    let mut minutes = Ticker::every(Duration::from_secs(60));
    loop {
        finder.round(Ticking.date(), battery::Kept.charge().percent, &mut Files::new(desk.card())).await;
        minutes.next().await;
    }
}
