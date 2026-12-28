// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::Address;

/// Another device, as the radio knows it. The same address with another kind is not the same device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Device {
    pub address: Address,
    pub(crate) kind: u8,
}

/// The devices that paired and are kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Devices<'e>(pub(crate) &'e [u8]);

/// What the second core tells, of what matters here. The numbers are those of Bluetooth and of ST's `ble_events.h`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event<'e> {
    /// The answer to a command, 0 when all went well, and what else it says.
    Answered {
        command: u16,
        status: u8,
        rest: &'e [u8],
    },
    /// There is memory again for what is to be sent.
    HasRoom,
    Connected {
        link: u16,
        device: Device,
        pace: LinkPace,
    },
    Disconnected {
        link: u16,
    },
    PaceChanged {
        pace: LinkPace,
    },
    /// The other side said yes or no to the pace that was asked for.
    PaceAnswered {
        is_accepted: bool,
    },
    PacketAgreed {
        bytes: u16,
    },
    CodeWanted,
    CodesToCompare(u32),
    /// The other side starts to pair, or to use the keys that both have.
    Securing,
    /// It lost the keys that this side still has.
    LostTheKeys,
    Paired {
        is_paired: bool,
    },
    Written {
        place: u16,
        offset: u16,
        /// More of the same is to come.
        goes_on: bool,
        bytes: &'e [u8],
    },
    GotTheMessage,
}

/// How often the two of a link meet, in units of 1.25 ms, and what goes with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LinkPace {
    pub interval: u16,
    pub latency: u16,
    pub timeout: u16,
}

struct Reader<'e>(&'e [u8]);

impl<'e> Reader<'e> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (taken, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take().map(|[byte]| byte)
    }

    fn word(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    fn device(&mut self) -> Option<Device> {
        let kind = self.byte()?;
        // From the last byte to the first.
        Some(Device { address: Address(Address(self.take()?).reversed()), kind })
    }

    fn pace(&mut self) -> Option<LinkPace> {
        Some(LinkPace { interval: self.word()?, latency: self.word()?, timeout: self.word()? })
    }
}

impl<'e> Event<'e> {
    /// The packet begins with the kind of the event and its length. None for what does not matter, or makes no sense.
    pub fn read(packet: &'e [u8]) -> Option<Self> {
        let mut packet = Reader(packet);
        let [kind, _] = packet.take()?;
        match kind {
            0x05 => {
                let status = packet.byte()?;
                let link = packet.word()?;
                (status == 0).then_some(Self::Disconnected { link })
            }
            0x0E => {
                let _more = packet.byte()?;
                Some(Self::Answered { command: packet.word()?, status: packet.byte()?, rest: packet.0 })
            }
            0x0F => {
                let [status, _more] = packet.take()?;
                Some(Self::Answered { command: packet.word()?, status, rest: &[] })
            }
            0x3E => Self::of_the_link(packet),
            0xFF => Self::of_st(packet),
            _ => None,
        }
    }

    fn of_the_link(mut packet: Reader<'e>) -> Option<Self> {
        let [kind, status] = packet.take()?;
        if status != 0 {
            return None;
        }
        match kind {
            // The second kind also says which passing addresses the two use.
            0x01 | 0x0A => {
                let link = packet.word()?;
                let _role = packet.byte()?;
                let device = packet.device()?;
                if kind == 0x0A {
                    packet.take::<12>()?;
                }
                Some(Self::Connected { link, device, pace: packet.pace()? })
            }
            0x03 => {
                let _link = packet.word()?;
                Some(Self::PaceChanged { pace: packet.pace()? })
            }
            _ => None,
        }
    }

    fn of_st(mut packet: Reader<'e>) -> Option<Self> {
        let kind = packet.word()?;
        // These say nothing but that they came (**Read** in `ble_events.h` of ST).
        match kind {
            0x0404 => return Some(Self::Securing),
            0x0405 => return Some(Self::LostTheKeys),
            0x0C16 => return Some(Self::HasRoom),
            _ => {}
        }
        // The rest are about one link, and there is only one.
        let _link = packet.word()?;
        Some(match kind {
            0x0401 => Self::Paired { is_paired: packet.byte()? == 0 },
            0x0402 => Self::CodeWanted,
            0x0409 => Self::CodesToCompare(u32::from_le_bytes(packet.take()?)),
            0x0800 => Self::PaceAnswered { is_accepted: packet.word()? == 0 },
            0x0C01 => {
                let place = packet.word()?;
                let offset = packet.word()?;
                let length = usize::from(packet.word()?);
                Self::Written {
                    place,
                    offset: offset & 0x7FFF,
                    goes_on: offset & 0x8000 != 0,
                    bytes: packet.0.get(..length)?,
                }
            }
            0x0C03 => Self::PacketAgreed { bytes: packet.word()? },
            0x0C17 => Self::GotTheMessage,
            _ => return None,
        })
    }
}

impl Iterator for Devices<'_> {
    type Item = Device;

    fn next(&mut self) -> Option<Device> {
        let mut entries = Reader(self.0);
        let device = entries.device()?;
        self.0 = entries.0;
        Some(device)
    }
}
