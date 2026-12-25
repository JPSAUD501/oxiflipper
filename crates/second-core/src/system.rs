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
    /// The installer gives way to the Bluetooth that is installed. The whole chip restarts then.
    LeaveTheInstaller,
}

impl System {
    pub fn packet(self) -> Packet {
        match self {
            Self::Pairings { address } => {
                const TO_SHARED_MEMORY: u8 = 1;
                const TELL_CHANGES: u8 = 1 << 1;
                Packet::new(0xFC75).bytes(&[15, TO_SHARED_MEMORY, TELL_CHANGES, 0]).long(address).long(0).long(0)
            }
            Self::Start => start(),
            Self::AskForTheFlash => Packet::new(0xFC73).byte(1),
            Self::Erasing(is_on) => Packet::new(0xFC69).byte(is_on.into()),
            Self::LoadKey(slot) => Packet::new(0xFC59).byte(slot),
            Self::UnloadKey(slot) => Packet::new(0xFC5E).byte(slot),
            Self::Restart => Packet::new(0xFC6F),
            Self::LeaveTheInstaller => Packet::new(0xFC5A),
        }
    }
}

/// What Bluetooth gets of the second core's memory, and how it keeps time. All as upstream has it, so that what fits
/// there fits here.
fn start() -> Packet {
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

    Packet::new(0xFC66)
        .bytes(&[0; 8])
        .word(68) // places in the table of services
        .word(8) // services
        .word(1344) // bytes of all their values
        .bytes(&[LINKS, 1, PIECES, BLOCKS])
        .word(PACKET)
        .word(500) // the clock is off by this many millionths at most
        .bytes(&[0, FROM_THE_SLOW_CRYSTAL])
        .long(u32::MAX) // a meeting of the two may last as long as there is something to say
        .word(0x148) // the fast crystal needs this long to start, in units of 2.44 us
        .bytes(&[1, OPTIONS, 0, 32, 0, 0, 1, 1])
        .word(1650)
        .bytes(&[0; 4])
        .bytes(&[BLUETOOTH_5_4, 0])
}

/// Where the second core says what it does without being asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SystemEvent {
    /// It is up, with Bluetooth or with ST's installer.
    Up {
        with_the_installer: bool,
    },
    /// The pairings changed, from this address on and this long.
    PairingsChanged {
        address: u32,
        length: u32,
    },
    /// Something in it went wrong, with ST's number for it.
    Trouble(u8),
    Other(u16),
}

impl SystemEvent {
    /// The packet begins with the kind of the event, which is 0xFF for all of these, and its length.
    pub fn read(packet: &[u8]) -> Option<Self> {
        let [0xFF, _, low, high, rest @ ..] = packet else { return None };
        Some(match (u16::from_le_bytes([*low, *high]), rest) {
            (0x9200, [with, ..]) => Self::Up { with_the_installer: *with != 0 },
            (0x9201, [why, ..]) => Self::Trouble(*why),
            (0x9202, _) => {
                let (address, rest) = rest.split_first_chunk()?;
                let length = rest.first_chunk()?;
                Self::PairingsChanged { address: u32::from_le_bytes(*address), length: u32::from_le_bytes(*length) }
            }
            (other, _) => Self::Other(other),
        })
    }
}

/// The answer to a [`System`] command: its number, and 0 when all went well.
pub fn answer(packet: &[u8]) -> Option<(u16, u8)> {
    match packet {
        [0x0E, _, _, low, high, status, ..] => Some((u16::from_le_bytes([*low, *high]), *status)),
        _ => None,
    }
}
