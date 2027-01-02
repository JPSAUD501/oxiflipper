// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Address;

/// Another device, as the radio knows it. The same address with another kind is not the same device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Device {
    pub address: Address,
    pub(crate) kind: u8,
}

/// The devices that paired and are kept, as the second core says them: each has [`Devices::EACH`] bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Devices<'e>(pub &'e [u8]);

impl Devices<'_> {
    pub const EACH: usize = 7;

    pub fn has(mut self, device: Device) -> bool {
        self.any(|one| one == device)
    }
}

/// How often the two of a link meet, in units of 1.25 ms, and what goes with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LinkPace {
    pub interval: u16,
    pub latency: u16,
    pub timeout: u16,
}

/// Reads what the second core tells, whose numbers are those of Bluetooth and of ST's `ble_events.h`. What is not there any
/// more is 0, and [`Reader::whole`] says so.
pub(crate) struct Reader<'e> {
    rest: &'e [u8],
    is_short: bool,
}

impl<'e> Reader<'e> {
    pub const fn new(packet: &'e [u8]) -> Self {
        Self { rest: packet, is_short: false }
    }

    #[inline(never)]
    pub fn byte(&mut self) -> u8 {
        let Some((byte, rest)) = self.rest.split_first() else {
            self.is_short = true;
            return 0;
        };
        self.rest = rest;
        *byte
    }

    #[inline(never)]
    pub fn word(&mut self) -> u16 {
        u16::from_le_bytes([self.byte(), self.byte()])
    }

    pub fn device(&mut self) -> Device {
        let kind = self.byte();
        let mut address = [0; 6];
        // From the last byte to the first.
        address.iter_mut().rev().for_each(|byte| *byte = self.byte());
        Device { address: Address(address), kind }
    }

    pub fn pace(&mut self) -> LinkPace {
        LinkPace { interval: self.word(), latency: self.word(), timeout: self.word() }
    }

    /// The rest, when all that was read was there.
    pub fn whole(&self) -> Option<&'e [u8]> {
        (!self.is_short).then_some(self.rest)
    }
}

impl Iterator for Devices<'_> {
    type Item = Device;

    fn next(&mut self) -> Option<Device> {
        let mut entries = Reader::new(self.0);
        let device = entries.device();
        self.0 = entries.whole()?;
        Some(device)
    }
}
