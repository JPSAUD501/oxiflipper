// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Level;
use oxiflipper_signal::bits::reversed;

use crate::{Message, Protocol};

/// The protocols whose codes have the same shape, so that one listener hears all of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Family {
    Nec,
    Samsung,
    Rc5,
    Rc6,
    Sirc,
    Pioneer,
    Kaseikyo,
    Rca,
}

/// The bits of a code. The first one that is sent is the lowest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Code {
    pub(crate) bits: u64,
    pub(crate) count: u32,
}

/// The shape of a code. All lengths are in microseconds.
#[derive(Debug)]
pub(crate) struct Shape {
    /// The mark and the space that a code starts with.
    pub(crate) lead: Option<(u32, u32)>,
    pub(crate) bits: Bits,
    /// How many bits a code can have, the most first.
    pub(crate) counts: &'static [u32],
    /// A longer space ends a code.
    pub(crate) split: u32,
    /// The silence before the first code.
    pub(crate) silence: u32,
    pub(crate) held: Held,
}

/// What makes a bit a 0 or a 1.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Bits {
    /// The space after a mark. The last bit needs one more mark to end.
    Spaces { mark: u32, zero: u32, one: u32 },
    /// The mark, with a space after it.
    Marks { space: u32, zero: u32, one: u32 },
    /// Which half of it is the mark. One bit may last twice as long.
    Halves { half: u32, one_starts: Level, wide: Option<u32> },
}

/// What a remote sends while its key stays down.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Held {
    /// The whole code again, after a silence.
    Whole(Gap),
    /// A short code that only says so. The silence after the code differs from the one between two short ones.
    Short { pulses: &'static [u32], first: Gap, then: Gap, heard: (u32, u32) },
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Gap {
    /// It always lasts the same.
    Lasts(u32),
    /// It fills what the code before it left of this time.
    Fills(u32),
}

const NEC: Shape = Shape {
    lead: Some((9000, 4500)),
    bits: Bits::Spaces { mark: 560, zero: 560, one: 1690 },
    counts: &[42, 32],
    split: 4000,
    silence: 110_000,
    held: Held::Short {
        pulses: &[9000, 2250, 560],
        first: Gap::Fills(110_000),
        then: Gap::Fills(110_000),
        heard: (4000, 150_000),
    },
};

const SAMSUNG: Shape = Shape {
    lead: Some((4500, 4500)),
    bits: Bits::Spaces { mark: 550, zero: 550, one: 1650 },
    counts: &[32],
    split: 5000,
    silence: 145_000,
    held: Held::Short {
        pulses: &[4500, 4500, 550, 1650, 550],
        first: Gap::Lasts(46_000),
        then: Gap::Lasts(97_000),
        heard: (30_000, 140_000),
    },
};

const RC5: Shape = Shape {
    lead: None,
    bits: Bits::Halves { half: 888, one_starts: Level::Low, wide: None },
    counts: &[14],
    split: 2700,
    silence: 27_000,
    held: Held::Whole(Gap::Lasts(27_000)),
};

const RC6: Shape = Shape {
    lead: Some((2666, 889)),
    bits: Bits::Halves { half: 444, one_starts: Level::High, wide: Some(4) },
    counts: &[21],
    split: 2700,
    silence: 27_000,
    held: Held::Whole(Gap::Lasts(27_000)),
};

const SIRC: Shape = Shape {
    lead: Some((2400, 600)),
    bits: Bits::Marks { space: 600, zero: 600, one: 1200 },
    counts: &[20, 15, 12],
    // Upstream waits for more than 9000. A held code of 20 ones leaves 6600, so there only the last one is heard.
    split: 5000,
    silence: 10_000,
    held: Held::Whole(Gap::Fills(45_000)),
};

const PIONEER: Shape = Shape {
    lead: Some((8500, 4225)),
    bits: Bits::Spaces { mark: 500, zero: 500, one: 1500 },
    // Upstream sends a bit more, a zero, whose space is lost in the silence. It hears codes with and without it.
    counts: &[33, 32],
    // Upstream waits for more than 26000. Remotes in its own captures leave 25400, so there only the last one is heard.
    split: 5000,
    silence: 26_000,
    held: Held::Whole(Gap::Lasts(26_500)),
};

const KASEIKYO: Shape = Shape {
    lead: Some((3456, 1728)),
    bits: Bits::Spaces { mark: 432, zero: 432, one: 1296 },
    counts: &[48],
    split: 4000,
    silence: 130_000,
    held: Held::Whole(Gap::Lasts(130_000)),
};

const RCA: Shape = Shape {
    lead: Some((4000, 4000)),
    bits: Bits::Spaces { mark: 500, zero: 1000, one: 2000 },
    counts: &[24],
    split: 4000,
    silence: 8000,
    held: Held::Whole(Gap::Lasts(8000)),
};

impl Family {
    /// When two of them hear a message in the same pulse, the first counts.
    pub(crate) const ALL: [Self; 8] =
        [Self::Nec, Self::Samsung, Self::Rc5, Self::Rc6, Self::Sirc, Self::Pioneer, Self::Kaseikyo, Self::Rca];

    pub(crate) const fn of(protocol: Protocol) -> Self {
        match protocol {
            Protocol::Nec | Protocol::NecExt | Protocol::Nec42 | Protocol::Nec42Ext => Self::Nec,
            Protocol::Samsung32 => Self::Samsung,
            Protocol::Rc5 | Protocol::Rc5X => Self::Rc5,
            Protocol::Rc6 => Self::Rc6,
            Protocol::Sirc | Protocol::Sirc15 | Protocol::Sirc20 => Self::Sirc,
            Protocol::Pioneer => Self::Pioneer,
            Protocol::Kaseikyo => Self::Kaseikyo,
            Protocol::Rca => Self::Rca,
        }
    }

    pub(crate) const fn shape(self) -> &'static Shape {
        match self {
            Self::Nec => &NEC,
            Self::Samsung => &SAMSUNG,
            Self::Rc5 => &RC5,
            Self::Rc6 => &RC6,
            Self::Sirc => &SIRC,
            Self::Pioneer => &PIONEER,
            Self::Kaseikyo => &KASEIKYO,
            Self::Rca => &RCA,
        }
    }

    /// What a code says, if what it has to check itself is right.
    pub(crate) fn message(self, code: Code) -> Option<Message> {
        let (protocol, address, command) = match (self, code.count) {
            (Self::Nec, 32) => {
                let [address, not_address, command, not_command] = code.bytes();
                if address == !not_address && command == !not_command {
                    (Protocol::Nec, address.into(), command.into())
                } else {
                    (Protocol::NecExt, code.field(0, 16), code.field(16, 16))
                }
            }
            (Self::Nec, _) => {
                let (address, command) = (code.field(0, 13), code.field(26, 8));
                if address ^ code.field(13, 13) == 0x1FFF && command ^ code.field(34, 8) == 0xFF {
                    (Protocol::Nec42, address, command)
                } else {
                    (Protocol::Nec42Ext, code.field(0, 26), code.field(26, 16))
                }
            }
            (Self::Samsung, _) => {
                let [address, same_address, command, not_command] = code.bytes();
                let is_right = address == same_address && command == !not_command;
                is_right.then_some((Protocol::Samsung32, address.into(), command.into()))?
            }
            (Self::Pioneer, _) => {
                let [address, not_address, command, not_command] = code.bytes();
                let is_right = address == !not_address && command == !not_command;
                is_right.then_some((Protocol::Pioneer, address.into(), command.into()))?
            }
            (Self::Rc5, _) => {
                let (address, command) = (code.reversed(3, 5), code.reversed(8, 6));
                // The second start bit is the highest bit of the command, the other way round.
                if code.bit(1) {
                    (Protocol::Rc5, address, command)
                } else {
                    (Protocol::Rc5X, address, 1 << 6 | command)
                }
            }
            (Self::Rc6, _) => {
                let is_right = code.field(0, 4) == 1;
                is_right.then_some((Protocol::Rc6, code.reversed(5, 8), code.reversed(13, 8)))?
            }
            (Self::Sirc, count) => {
                let protocol = match count {
                    12 => Protocol::Sirc,
                    15 => Protocol::Sirc15,
                    _ => Protocol::Sirc20,
                };
                (protocol, code.field(7, count - 7), code.field(0, 7))
            }
            (Self::Kaseikyo, _) => {
                let (maker, genres, command, id) =
                    (code.field(0, 16), code.field(20, 8), code.field(28, 10), code.field(38, 2));
                // The first half of the genre comes first, and is the higher one in the address.
                let genres = genres >> 4 | (genres & 0xF) << 4;
                let address = id << 24 | maker << 8 | genres;
                (code == kaseikyo(address, command)).then_some((Protocol::Kaseikyo, address, command))?
            }
            (Self::Rca, _) => {
                let (address, command) = (code.field(0, 4), code.field(4, 8));
                let is_right = address ^ code.field(12, 4) == 0xF && command ^ code.field(16, 8) == 0xFF;
                is_right.then_some((Protocol::Rca, address, command))?
            }
        };
        Message::new(protocol, address, command)
    }

    /// The bit that changes with each press. While it stays the same, the key was held.
    pub(crate) fn toggle(self, code: Code) -> Option<bool> {
        match self {
            Self::Rc5 => Some(code.bit(2)),
            Self::Rc6 => Some(code.bit(4)),
            _ => None,
        }
    }
}

impl Code {
    pub(crate) const EMPTY: Self = Self { bits: 0, count: 0 };

    pub(crate) fn of(message: &Message, is_toggled: bool) -> Self {
        let (address, command, toggle) = (message.address(), message.command(), u32::from(is_toggled));
        match message.protocol() {
            Protocol::Nec | Protocol::Pioneer => {
                Self::EMPTY.with(address, 8).with(!address, 8).with(command, 8).with(!command, 8)
            }
            Protocol::NecExt => Self::EMPTY.with(address, 16).with(command, 16),
            Protocol::Nec42 => Self::EMPTY.with(address, 13).with(!address, 13).with(command, 8).with(!command, 8),
            Protocol::Nec42Ext => Self::EMPTY.with(address, 26).with(command, 16),
            Protocol::Samsung32 => Self::EMPTY.with(address, 8).with(address, 8).with(command, 8).with(!command, 8),
            Protocol::Rc5 => {
                Self::EMPTY.with(0b11, 2).with(toggle, 1).with_reversed(address, 5).with_reversed(command, 6)
            }
            Protocol::Rc5X => {
                Self::EMPTY.with(0b01, 2).with(toggle, 1).with_reversed(address, 5).with_reversed(command, 6)
            }
            // A start bit, and three bits of the mode, which is 0.
            Protocol::Rc6 => {
                Self::EMPTY.with(0b0001, 4).with(toggle, 1).with_reversed(address, 8).with_reversed(command, 8)
            }
            Protocol::Sirc => Self::EMPTY.with(command, 7).with(address, 5),
            Protocol::Sirc15 => Self::EMPTY.with(command, 7).with(address, 8),
            Protocol::Sirc20 => Self::EMPTY.with(command, 7).with(address, 13),
            Protocol::Kaseikyo => kaseikyo(address, command),
            Protocol::Rca => Self::EMPTY.with(address, 4).with(command, 8).with(!address, 4).with(!command, 8),
        }
    }

    pub(crate) fn push(&mut self, bit: bool) {
        *self = self.with(bit.into(), 1);
    }

    pub(crate) fn bit(self, at: u32) -> bool {
        self.bits >> at & 1 == 1
    }

    /// Up to 32 bits, the lowest of them first.
    fn field(self, from: u32, count: u32) -> u32 {
        (self.bits >> from) as u32 & (u32::MAX >> (32 - count))
    }

    /// Up to 32 bits, the highest of them first.
    fn reversed(self, from: u32, count: u32) -> u32 {
        reversed(self.bits >> from, count) as u32
    }

    fn bytes(self) -> [u8; 4] {
        (self.bits as u32).to_le_bytes()
    }

    fn with(self, number: u32, count: u32) -> Self {
        let field = u64::from(number & (u32::MAX >> (32 - count)));
        Self { bits: self.bits | field << self.count, count: self.count + count }
    }

    fn with_reversed(self, number: u32, count: u32) -> Self {
        self.with(reversed(number.into(), count) as u32, count)
    }
}

/// The number of the maker, the genre and the command, with a check of the maker and one of the rest.
fn kaseikyo(address: u32, command: u32) -> Code {
    let (id, maker, genre, subgenre) = (address >> 24, address >> 8 & 0xFFFF, address >> 4 & 0xF, address & 0xF);
    let check = [0, 4, 8, 12].iter().fold(0, |check, shift| check ^ maker >> shift);
    let code =
        Code::EMPTY.with(maker, 16).with(check, 4).with(genre, 4).with(subgenre, 4).with(command, 10).with(id, 2);
    let [_, _, third, fourth, fifth, ..] = code.bits.to_le_bytes();
    code.with(u32::from(third ^ fourth ^ fifth), 8)
}
