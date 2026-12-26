// SPDX-License-Identifier: GPL-3.0-only

//! Bluetooth on the side of the app.

use oxiflipper_kit::{Bluetooth, BluetoothRole, Refusal, bluetooth::Beacon, hid::Report};

use super::hardware::Far;
use crate::{
    Request,
    bluetooth::{LONGEST_ROLE, OnBluetooth, RoleBytes},
    hardware::{ROW, Rest},
};

const GROUP: Request<'static> = Request::Bluetooth(Rest::FOLLOWS);

impl Far<'_, '_> {
    fn phone(&mut self, ask: OnBluetooth<'_>) -> Result<(), Refusal> {
        self.ask(GROUP, ask, |_| Ok(()))
    }
}

impl Bluetooth for Far<'_, '_> {
    fn be(&mut self, role: BluetoothRole<'_>) -> Result<(), Refusal> {
        let mut room = [0; LONGEST_ROLE];
        self.phone(OnBluetooth::Be(RoleBytes::new(&role, &mut room).ok_or(Refusal::NotPossible)?))
    }

    fn press(&mut self, report: Report) -> Result<(), Refusal> {
        self.phone(OnBluetooth::Press(report))
    }

    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        let bytes = &bytes[..bytes.len().min(ROW)];
        let count: u16 = self.ask(GROUP, OnBluetooth::Send { channel, bytes }, |answer| answer.take())?;
        Ok(bytes.len().min(count.into()))
    }

    fn forget(&mut self) -> Result<(), Refusal> {
        self.phone(OnBluetooth::Forget)
    }

    fn beacon(&mut self, beacon: &Beacon) -> Result<(), Refusal> {
        self.phone(OnBluetooth::Beacon(*beacon))
    }
}
