// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Needs;
use oxiflipper_device::bluetooth::{Bluetooth, BluetoothCommands, NotTested, Run, Test, Version};

use crate::{Calls, Takes};

/// The commands of the radio of the second core, for as long as this is there. No screen tests it, so there is no job, and
/// `radio` is the driver of the device. It has the radio only for as long as a test goes on, so nothing is lent before.
pub async fn serve_bluetooth(calls: &Calls, radio: &mut impl Bluetooth) -> ! {
    let mut commands = BluetoothCommands::new(BluetoothDoor { calls, radio });
    calls.meeting.serve(&mut commands).await
}

/// The radio of the second core, as the commands ask for it.
struct BluetoothDoor<'c, B> {
    calls: &'c Calls,
    radio: &'c mut B,
}

impl<B: Bluetooth> Bluetooth for BluetoothDoor<'_, B> {
    fn can_test(&self) -> bool {
        self.calls.turns.settings().is_debug && self.radio.can_test()
    }

    async fn version(&mut self) -> Option<Version> {
        self.radio.version().await
    }

    fn has_company(&self) -> bool {
        self.radio.has_company()
    }

    async fn begin(&mut self, test: Test) -> Result<(), NotTested> {
        self.radio.begin(test).await
    }

    fn goes_on(&self) -> bool {
        self.radio.goes_on()
    }

    fn strength(&mut self) -> Option<i32> {
        self.radio.strength()
    }

    async fn end(&mut self) -> u32 {
        self.radio.end().await
    }
}

impl<B: Bluetooth> Takes for BluetoothCommands<BluetoothDoor<'_, B>> {
    /// The driver takes the radio of the second core from its own owner. Here the display says that something is sent, and
    /// Back stops it.
    fn needs(run: &Run) -> Option<Needs> {
        matches!(run, Run::Test { .. }).then_some(Needs::NOTHING)
    }
}
