// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, Name, Pairing, Profile};
use oxiflipper_stays::Stays;

use crate::{bluetooth, usb};

/// Who the device says it is at a cable. A name that is empty is not told.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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

/// Which address the device has while an app is something by Bluetooth.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum AppAddress {
    /// One that is only this app's on this device, and the same each time. So a computer that knows the device by another
    /// app takes this one for something new, and pairs with both.
    #[default]
    Own,
    /// The one that Momentum's app has, which gives this number (`mac_xor`). A computer that paired with that one finds
    /// this one.
    Numbered(u16),
    /// What the person chose.
    Chosen(Address),
}

impl Default for UsbIdentity {
    fn default() -> Self {
        Self::COMMON
    }
}

impl UsbIdentity {
    pub const COMMON: Self =
        Self { vendor: usb::VENDOR, product: usb::PRODUCT, manufacturer: Name::EMPTY, name: Name::EMPTY };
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

    /// What the device is while the app of this folder is open. An empty name becomes that of the app and that of the
    /// device, as in `Air Mouse Anelo`. The address is never that of the device itself, and [`AppAddress::Own`] is not that
    /// of the remote or of a script either.
    pub fn of_app(
        flipper: Address,
        flipper_name: &str,
        folder: &str,
        app_name: &str,
        address: AppAddress,
        name: Name<19>,
    ) -> Self {
        let own = beside(next_to(next_to(flipper)), number_of(folder));
        let mut usual_name = Name::new(app_name);
        usual_name.push(" ");
        usual_name.push(flipper_name);
        Self {
            address: match address {
                AppAddress::Numbered(number) => beside(next_to(flipper), number),
                AppAddress::Chosen(address) if ![flipper, OF_NOBODY].contains(&address) => address,
                AppAddress::Own | AppAddress::Chosen(_) => own,
            },
            name: if name.is_empty() { usual_name } else { name },
        }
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

/// Another one for each number, where upstream has it.
const fn beside(address: Address, number: u16) -> Address {
    let [a, b, c, d, e, f] = address.0;
    let [high, low] = number.to_be_bytes();
    Address([a, b, c, d, e ^ high, f ^ low])
}

/// FNV-1a, folded. It only has to be the same each time, and rarely that of another folder.
const fn number_of(folder: &str) -> u16 {
    let (bytes, mut hash, mut at) = (folder.as_bytes(), 0x811C_9DC5_u32, 0);
    while at < bytes.len() {
        hash = (hash ^ bytes[at].to_ascii_lowercase() as u32).wrapping_mul(0x0100_0193);
        at += 1;
    }
    (hash >> 16) as u16 ^ hash as u16
}
