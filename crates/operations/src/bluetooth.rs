// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Needs;
use oxiflipper_device::bluetooth::{Bluetooth, BluetoothCommands, NotTested, Run, Test, Version};

use crate::{Station, Takes};

/// The radio of the second core, as the commands ask for it. `radio` is the driver of the device, which has the radio only
/// for as long as a test goes on.
pub struct BluetoothDoor<'s, B> {
    station: &'s Station,
    radio: B,
}

impl<'s, B> BluetoothDoor<'s, B> {
    pub const fn new(station: &'s Station, radio: B) -> Self {
        Self { station, radio }
    }
}

impl<B: Bluetooth> Bluetooth for BluetoothDoor<'_, B> {
    fn can_test(&self) -> bool {
        self.station.settings().is_debug && self.radio.can_test()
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
