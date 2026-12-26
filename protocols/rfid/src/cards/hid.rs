// SPDX-License-Identifier: GPL-3.0-only

//! The cards that send every bit twice, the second time turned around: HID and those that do as HID does.

use oxiflipper_signal::{Crc, bits};

use super::{Bytes, Check};
use crate::Protocol;
use crate::code::{Code, odd_parity};
use crate::wiegand::{Format, Numbers, Wiegand};

/// How many bits a HID card has behind its start.
const BITS: u8 = 44;

/// What comes before the 26 bits of an H10301 card: the maker, and how many bits there are.
const H10301_START: u64 = 0b00_0000_1000_0000_0001;

/// A card with 26 bits, the most common format there is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct H10301 {
    pub facility: u8,
    pub number: u16,
}

impl H10301 {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { facility: data[0], number: u16::from_be_bytes([data[1], data[2]]) }
    }

    pub(super) fn write(&self, data: &mut Bytes) {
        data[0] = self.facility;
        data[1..3].copy_from_slice(&self.number.to_be_bytes());
    }

    pub(crate) fn wiegand(&self) -> Option<Wiegand> {
        Format::H10301.write(Numbers { facility: Some(self.facility.into()), number: self.number.into() })
    }
}

pub(super) fn close_h10301(data: &Bytes, code: &mut Code) {
    let wiegand = H10301::read(data).wiegand().map_or(0, |wiegand| wiegand.bits());
    code.set(0, 8, 0x1D);
    code.write_pairs(8, BITS.into(), &(H10301_START << 46 | wiegand << 20).to_be_bytes());
}

pub(super) fn open_h10301(code: &Code, data: &mut Bytes) -> bool {
    code.read_pairs::<6>(8, BITS.into()).is_some_and(|sent| take_h10301(&sent, data))
}

fn take_h10301(sent: &[u8], data: &mut Bytes) -> bool {
    data[..3].copy_from_slice(&bits::read(sent, 19, 24).to_be_bytes()[5..]);
    let has_parity = H10301::read(data).wiegand().is_some_and(|right| right.bits() == bits::read(sent, 18, 26));
    bits::read(sent, 0, 18) == H10301_START && has_parity
}

/// A card of HID with any number of bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HidProx {
    Known(Wiegand),
    /// The 44 bits of a card that does not say how many of them count.
    Unknown(u64),
}

impl HidProx {
    pub(super) fn read(data: &Bytes) -> Self {
        let bits = bits::read(data, 0, BITS.into());
        // The highest one is a mark, and what is behind it counts. Cards with 26 to 36 bits have another mark before
        // that one, and those with 37 have none.
        let below = |mark: u32| Wiegand::new(mark as u8, bits & ((1 << mark) - 1));
        let known = match 63 - (bits | 1).leading_zeros() {
            mark @ 38.. => below(mark),
            37 => match 63 - (bits & ((1 << 37) - 1) | 1).leading_zeros() {
                mark @ 26.. => below(mark),
                _ => None,
            },
            _ => below(37),
        };
        known.map_or(Self::Unknown(bits), Self::Known)
    }

    /// False when a card has no place for that many bits, or does not say it.
    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        let bits = match *self {
            Self::Unknown(bits) => bits,
            Self::Known(wiegand) => {
                wiegand.bits()
                    | match wiegand.length() {
                        length @ 26..=36 => 1 << 37 | 1 << length,
                        37 => 0,
                        length @ 38..=43 => 1 << length,
                        _ => return false,
                    }
            }
        };
        bits::write(data, 0, BITS.into(), bits);
        bits >> BITS == 0 && Self::read(data) == *self
    }
}

pub(super) fn close_hid(data: &Bytes, code: &mut Code) {
    code.set(0, 8, 0x1D);
    code.write_pairs(8, BITS.into(), data);
}

pub(super) fn open_hid(code: &Code, data: &mut Bytes) -> bool {
    code.read_pairs(8, BITS.into()).is_some_and(|sent| {
        *data = sent;
        true
    })
}

/// Some HID cards send just what a card of a narrower protocol sends, and are that one. Whoever starts to listen in the
/// middle of the start would take one for the other, because an H10301 card is over before a HID card is, and an FDX-A
/// one starts before it.
pub(super) fn narrower(data: &Bytes) -> Option<(Protocol, Bytes)> {
    let mut taken = Bytes::default();
    if take_h10301(data, &mut taken) {
        return Some((Protocol::H10301, taken));
    }
    // The end of the data is the first half of the start of FDX-A.
    (data[5] == 0 && FdxA::has_parity(data)).then_some((Protocol::FdxA, *data))
}

/// How many bits the long card has behind its start.
const LONG_BITS: u8 = 92;

/// A card of HID with twice the bits. What they mean is not known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HidExtended {
    /// 92 bits, as one number.
    pub bits: u128,
}

impl HidExtended {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { bits: data.iter().fold(0, |bits, byte| bits << 8 | u128::from(*byte)) >> 4 }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        data.copy_from_slice(&(self.bits << 4).to_be_bytes()[4..]);
        self.bits >> LONG_BITS == 0
    }
}

pub(super) fn close_extended(data: &Bytes, code: &mut Code) {
    code.set(0, 8, 0x1D);
    code.write_pairs(8, LONG_BITS.into(), data);
}

pub(super) fn open_extended(code: &Code, data: &mut Bytes) -> bool {
    code.read_pairs(8, LONG_BITS.into()).is_some_and(|sent| {
        *data = sent;
        true
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Paradox {
    pub facility: u8,
    pub number: u16,
}

impl Paradox {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { facility: bits::read(data, 10, 8) as u8, number: bits::read(data, 18, 16) as u16 }
    }

    /// Ten zeros come first, and two ones last, as Proxmark3 has it in `client/src/cmdlfparadox.c`.
    pub(super) fn write(&self, data: &mut Bytes) {
        bits::write(data, 10, 8, self.facility.into());
        bits::write(data, 18, 16, self.number.into());
        bits::write(data, 34, 8, self.checksum().into());
        bits::write(data, 42, 2, 0b11);
    }

    pub(super) fn check(data: &Bytes) -> Check {
        Check { found: bits::read(data, 34, 8) as u16, right: Self::read(data).checksum() }
    }

    /// Of what is sent and not of what it means: four zeros, and then the pairs up to the last bit of the number.
    fn checksum(&self) -> u16 {
        const CRC: Crc = Crc { width: 8, polynomial: 0x31, start: 0, is_reflected: true, flip: 6 };
        let mut data = [0; 5];
        bits::write(&mut data, 10, 8, self.facility.into());
        bits::write(&mut data, 18, 16, self.number.into());
        let mut code = Code::EMPTY;
        code.write_pairs(4, 34, &data);
        CRC.of(&core::array::from_fn::<_, 9, _>(|at| code.byte(8 * at)))
    }
}

pub(super) fn close_paradox(data: &Bytes, code: &mut Code) {
    code.set(0, 8, 0x0F);
    code.write_pairs(8, BITS.into(), data);
}

/// The chip of an animal, of the older kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FdxA {
    /// Five numbers of seven bits.
    pub id: [u8; 5],
}

impl FdxA {
    pub(super) fn read(data: &Bytes) -> Self {
        Self { id: core::array::from_fn(|at| data[at] & 0x7F) }
    }

    pub(super) fn write(&self, data: &mut Bytes) -> bool {
        for (byte, part) in data.iter_mut().zip(self.id) {
            *byte = (odd_parity(part.into()) as u8) << 7 | part;
        }
        self.id.iter().all(|part| *part < 0x80)
    }

    pub(super) fn correct(data: &mut Bytes) {
        Self::read(data).write(data);
    }

    pub(super) fn has_parity(data: &Bytes) -> bool {
        data[..5].iter().all(|byte| odd_parity((*byte).into()) == 0)
    }
}

pub(super) fn close_fdx_a(data: &Bytes, code: &mut Code) {
    code.set(0, 16, 0x551D);
    code.write_pairs(16, 40, data);
}

pub(super) fn open_fdx_a(code: &Code, data: &mut Bytes) -> bool {
    code.read_pairs(16, 40).is_some_and(|sent| {
        *data = sent;
        FdxA::has_parity(data)
    })
}
