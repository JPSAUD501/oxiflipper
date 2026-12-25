// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_files::{SAVED_HEADER, Saved, SavedFault, saved_header};

const KIND: u8 = 0x18;
/// The bytes that come before those of the devices: the header and the keys.
const START: usize = SAVED_HEADER + 32;

/// What the keys of every device come from. Who has them can listen to its links and follow it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RootKeys {
    /// ERK.
    pub encryption: [u8; 16],
    /// IRK.
    pub identity: [u8; 16],
}

/// The devices that this one knows, as `.bt.keys` has them. There is one file for the phone apps and another for the
/// remote, `.bt_hid.keys`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pairings<'a> {
    pub keys: RootKeys,
    /// The memory of the radio stack, that only it can read.
    pub devices: &'a [u8],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PairingsFault {
    File(SavedFault),
    /// A newer firmware wrote it, with this version.
    Newer(u8),
    /// It holds more than the radio stack has room for, or not even the keys.
    Size,
}

impl RootKeys {
    /// The ones of a file that has none, from when every device had these. Whoever knows that can listen, so a device that
    /// still has them is better off when its owner pairs the phone again with new ones.
    pub const OF_EVERYONE: Self = Self {
        encryption: *b"\xFE\xDC\xBA\x09\x87\x65\x43\x21\xFE\xDC\xBA\x09\x87\x65\x43\x21",
        identity: *b"\x12\x34\x56\x78\x9A\xBC\xDE\xF0\x12\x34\x56\x78\x9A\xBC\xDE\xF0",
    };
}

impl fmt::Debug for RootKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RootKeys(..)")
    }
}

impl<'a> Pairings<'a> {
    /// The memory that the two cores share for this: 507 words, which ST calls the NVM of BLE in SRAM.
    pub const MOST_DEVICE_BYTES: usize = 507 * 4;
    /// The most bytes of the file.
    pub const LONGEST: usize = START + Self::MOST_DEVICE_BYTES;

    pub fn read(file: &'a [u8]) -> Result<Self, PairingsFault> {
        let saved = Saved::read(KIND, file).map_err(PairingsFault::File)?;
        let (keys, devices) = match saved.version {
            0 => (RootKeys::OF_EVERYONE, saved.data),
            1 => {
                let (encryption, rest) = saved.data.split_first_chunk().ok_or(PairingsFault::Size)?;
                let (identity, devices) = rest.split_first_chunk().ok_or(PairingsFault::Size)?;
                (RootKeys { encryption: *encryption, identity: *identity }, devices)
            }
            newer => return Err(PairingsFault::Newer(newer)),
        };
        if devices.len() > Self::MOST_DEVICE_BYTES {
            return Err(PairingsFault::Size);
        }
        Ok(Self { keys, devices })
    }

    /// The file is this, and then the bytes of the devices as they are.
    pub fn start(&self) -> [u8; START] {
        let RootKeys { encryption, identity } = &self.keys;
        let header = saved_header(KIND, 1, &[encryption, identity, self.devices]);
        let mut start = [0; START];
        let parts = header.iter().chain(encryption).chain(identity);
        start.iter_mut().zip(parts).for_each(|(to, from)| *to = *from);
        start
    }
}

/// `.bt.settings`, that says whether Bluetooth is on.
const SWITCH_KIND: u8 = 0x19;
pub const SWITCH_LENGTH: usize = SAVED_HEADER + 1;

/// None when it cannot be read, and then upstream has it off.
pub fn read_switch(file: &[u8]) -> Option<bool> {
    match Saved::read(SWITCH_KIND, file) {
        Ok(Saved { version: 0, data: [is_on] }) => Some(*is_on != 0),
        _ => None,
    }
}

/// The whole file.
pub fn switch(is_on: bool) -> [u8; SWITCH_LENGTH] {
    let value = [u8::from(is_on)];
    let mut file = [0; SWITCH_LENGTH];
    let header = saved_header(SWITCH_KIND, 0, &[&value]);
    file.iter_mut().zip(header.iter().chain(&value)).for_each(|(to, from)| *to = *from);
    file
}
