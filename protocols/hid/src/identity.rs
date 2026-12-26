// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, Name, Pairing, Profile};

use crate::{bluetooth, usb};

/// Who the device says it is at a cable. A name that is empty is not told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UsbIdentity {
    pub vendor: u16,
    pub product: u16,
    pub manufacturer: Name<31>,
    pub name: Name<31>,
}

/// What a disk says of itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DiskIdentity {
    pub usb: UsbIdentity,
    /// The number of this one. An empty one is that of the device.
    pub serial: Name<31>,
    /// These three are what a computer shows as the name of the disk.
    pub maker: Name<8>,
    pub model: Name<16>,
    pub revision: Name<4>,
}

/// Who the device says it is by Bluetooth. Make one with [`BluetoothIdentity::of`] or
/// [`BluetoothIdentity::of_remote`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BluetoothIdentity {
    pub address: Address,
    pub name: Name<19>,
}

impl Default for UsbIdentity {
    fn default() -> Self {
        Self { vendor: usb::VENDOR, product: usb::PRODUCT, manufacturer: Name::EMPTY, name: Name::EMPTY }
    }
}

/// The Flipper's own, as Momentum has it.
impl Default for DiskIdentity {
    fn default() -> Self {
        let (manufacturer, name) = (Name::new("Flipper Devices Inc."), Name::new("Flipper"));
        Self {
            usb: UsbIdentity { vendor: 0x0483, product: 0x5720, manufacturer, name },
            serial: Name::EMPTY,
            maker: Name::new("Flipper"),
            model: Name::new("Mass Storage"),
            revision: Name::new("0001"),
        }
    }
}

/// The one that Momentum's Bluetooth has before it gets a real one. It is the same in every Flipper.
const OF_NOBODY: Address = Address([0x72, 0x57, 0xAC, 0xD8, 0x7A, 0x6C]);

impl BluetoothIdentity {
    /// What the person chose, and the usual in place of an address or a name that they did not choose. The usual address
    /// is next to the Flipper's own, so that a phone that knows the Flipper does not take the keyboard for it. So who
    /// chooses the Flipper's own gets that one too.
    pub fn of(flipper: Address, flipper_name: &str, address: Option<Address>, name: Name<19>) -> Self {
        let mut usual = next_to(flipper);
        usual.0[5] ^= 2;
        let mut usual_name = Name::new("Keyboard ");
        usual_name.push(flipper_name);
        Self {
            address: address.filter(|address| ![flipper, OF_NOBODY].contains(address)).unwrap_or(usual),
            name: if name.is_empty() { usual_name } else { name },
        }
    }

    /// The remote control. Its address is not the one of a script, so a computer can know both.
    pub fn of_remote(flipper: Address, flipper_name: &str, name: Name<19>) -> Self {
        let mut usual_name = Name::new("Control ");
        usual_name.push(flipper_name);
        Self { address: next_to(flipper), name: if name.is_empty() { usual_name } else { name } }
    }

    /// The keyboard with this name, as it is when the person did not ask for another way to pair.
    pub const fn profile(self) -> Profile {
        Profile {
            address: self.address,
            name: self.name,
            service: bluetooth::SERVICE_NUMBER,
            appearance: bluetooth::APPEARANCE,
            pairing: Pairing::CompareCodes,
            keeps_devices: true,
        }
    }
}

const fn next_to(flipper: Address) -> Address {
    let [a, b, c, middle, e, f] = flipper.0;
    Address([a, b, c, middle.wrapping_add(1), e, f])
}
