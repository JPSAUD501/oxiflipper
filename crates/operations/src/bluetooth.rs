// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Needs;
use oxiflipper_device::bluetooth::{Bluetooth, BluetoothCommands, Run};

use crate::{Calls, Takes};

/// The commands of the radio of the second core, for as long as this is there. No screen tests it, so there is no job, and
/// `radio` is the driver of the device. It has the radio only for as long as a test goes on, so nothing is lent before.
pub async fn serve_bluetooth(calls: &Calls, radio: impl Bluetooth) -> ! {
    calls.meeting.serve(&mut BluetoothCommands::new(radio)).await
}

impl<B: Bluetooth> Takes for BluetoothCommands<B> {
    /// The driver takes the radio of the second core from its own owner. Here the display says that something is sent, and
    /// Back stops it.
    fn needs(run: &Run) -> Option<Needs> {
        matches!(run, Run::Test { .. }).then_some(Needs::NOTHING)
    }
}
