// SPDX-License-Identifier: GPL-3.0-only

//! What ST's core does besides Bluetooth, over a channel of its own. The numbers are those of ST's `shci.h`.

use crate::Packet;

/// Nothing here changes what the second core has in its flash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    /// Where the pairings are, for the second core to keep them in the shared memory instead of in the flash.
    Pairings { address: u32 },
    /// Bluetooth starts.
    Start,
    /// When its time counts, the second core takes a semaphore, and this core leaves the flash alone. Otherwise it stops
    /// this core whenever it reads the flash.
    AskForTheFlash,
    /// Before the first page is erased, and after the last.
    Erasing(bool),
    /// Puts a key in AES1, that no program can read.
    LoadKey(u8),
    /// Takes the key out of AES1.
    UnloadKey(u8),
    /// It starts over, as after a reset, when it is let go again.
    Restart,
}

impl System {
    pub fn write(self, packet: &mut Packet) {
        let (number, slot) = match self {
            Self::Pairings { address } => {
                const TO_SHARED_MEMORY: u8 = 1;
                const TELL_CHANGES: u8 = 1 << 1;
                packet.start(0xFC75).bytes(&[15, TO_SHARED_MEMORY, TELL_CHANGES, 0]).long(address).bytes(&[0; 8]);
                return;
            }
            Self::Start => {
                packet.start(0xFC66).bytes(&START);
                return;
            }
            Self::Restart => {
                packet.start(0xFC6F);
                return;
            }
            Self::AskForTheFlash => (0xFC73, 1),
            Self::Erasing(is_on) => (0xFC69, is_on.into()),
            Self::LoadKey(slot) => (0xFC59, slot),
            Self::UnloadKey(slot) => (0xFC5E, slot),
        };
        packet.start(number).byte(slot);
    }
}

/// What Bluetooth gets of the second core's memory, and how it keeps time. All as upstream has it, so that what fits
/// there fits here.
const START: [u8; 46] = {
    /// The most bytes in one packet (MTU).
    const PACKET: u16 = 414;
    const LINKS: u8 = 2;
    /// What ST's `ble_bufsize.h` asks for, for writes that come in pieces: two for each 18 bytes of a packet.
    const PIECES: u8 = (PACKET.div_ceil(18) * 2) as u8;
    /// And for all that is on its way: ST's formula for these links and packets, with the pieces.
    const BLOCKS: u8 = 96;
    /// The name can only be read, more than one signal at a time, and the second way to choose channels.
    const OPTIONS: u8 = 1 << 2 | 1 << 3 | 1 << 4;
    const FROM_THE_SLOW_CRYSTAL: u8 = 1;
    const BLUETOOTH_5_4: u8 = 13;
    const PLACES: [u8; 2] = 68_u16.to_le_bytes();
    const SERVICES: [u8; 2] = 8_u16.to_le_bytes();
    const VALUES: [u8; 2] = 1344_u16.to_le_bytes();
    const LONGEST: [u8; 2] = PACKET.to_le_bytes();
    /// The clock is off by this many millionths at most.
    const OFF_BY: [u8; 2] = 500_u16.to_le_bytes();
    /// The fast crystal needs this long to start, in units of 2.44 us.
    const CRYSTAL: [u8; 2] = 0x148_u16.to_le_bytes();
    const LONGEST_SIGNAL: [u8; 2] = 1650_u16.to_le_bytes();

    #[rustfmt::skip]
    let bytes = [
        0, 0, 0, 0, 0, 0, 0, 0,
        PLACES[0], PLACES[1], // in the table of services
        SERVICES[0], SERVICES[1],
        VALUES[0], VALUES[1], // bytes of all of them
        LINKS, 1, PIECES, BLOCKS,
        LONGEST[0], LONGEST[1],
        OFF_BY[0], OFF_BY[1],
        0, FROM_THE_SLOW_CRYSTAL,
        0xFF, 0xFF, 0xFF, 0xFF, // a meeting of the two may last as long as there is something to say
        CRYSTAL[0], CRYSTAL[1],
        1, OPTIONS, 0, 32, 0, 0, 1, 1,
        LONGEST_SIGNAL[0], LONGEST_SIGNAL[1],
        0, 0, 0, 0,
        BLUETOOTH_5_4, 0,
    ];
    bytes
};

/// Where the second core says what it does without being asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SystemEvent {
    /// It is up, with Bluetooth or with ST's installer.
    Up { with_the_installer: bool },
    /// The pairings changed. It also says which bytes, and nobody says how many of them all count.
    PairingsChanged,
    /// Something in it went wrong, with ST's number for it.
    Trouble(u8),
    /// Nothing that matters here.
    Other,
}

impl SystemEvent {
    /// A packet of the system channel. The ones of Bluetooth begin in the same way, with 0xFF and the length, so only the
    /// channel tells them apart.
    pub fn read(packet: &[u8]) -> Self {
        let [0xFF, _, low, high, rest @ ..] = packet else { return Self::Other };
        match (u16::from_le_bytes([*low, *high]), rest) {
            (0x9200, [with, ..]) => Self::Up { with_the_installer: *with != 0 },
            (0x9201, [why, ..]) => Self::Trouble(*why),
            (0x9202, _) => Self::PairingsChanged,
            _ => Self::Other,
        }
    }
}

/// The answer to a [`System`] command: its number, and 0 when all went well.
pub fn answer(packet: &[u8]) -> Option<(u16, u8)> {
    match packet {
        [0x0E, _, _, low, high, status, ..] => Some((u16::from_le_bytes([*low, *high]), *status)),
        _ => None,
    }
}
