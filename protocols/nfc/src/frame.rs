// SPDX-License-Identifier: GPL-3.0-only

use crate::Bytes;

/// The longest frame, with its checksum. ISO14443-4 has names for longer ones, and Momentum asks for no more either.
pub const LONGEST_FRAME: usize = 256;

/// The longest frame with a parity bit after each byte, in bytes.
pub const LONGEST_STREAM: usize = LONGEST_FRAME / 8 * 9;

/// What goes over the air at once. The first bit is the lowest one of the first byte.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Frame {
    bytes: Bytes<LONGEST_FRAME>,
    /// How many bits of the last byte are there. None is all of them.
    last: Option<u8>,
    parity: Parity,
}

/// The bit after each byte that type A has.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
enum Parity {
    /// It makes the number of ones odd, so the radio can add and check it.
    #[default]
    Odd,
    /// It is part of what is said, as in MIFARE Classic, which encrypts it.
    Own([u8; LONGEST_FRAME / 8]),
}

impl Frame {
    pub const fn new() -> Self {
        Self { bytes: Bytes::new(), last: None, parity: Parity::Odd }
    }

    /// A few bits that are no whole byte, such as the question that wakes a card of type A.
    pub fn short(bits: u8, count: u8) -> Self {
        let mut frame = Self::new();
        frame.push_bits(bits, count);
        frame
    }

    pub fn clear(&mut self) {
        self.bytes.clear();
        self.last = None;
        self.parity = Parity::Odd;
    }

    pub fn push(&mut self, byte: u8) {
        self.extend(&[byte]);
    }

    pub fn extend(&mut self, bytes: &[u8]) {
        if self.is_whole() {
            self.bytes.extend(bytes);
        } else {
            bytes.iter().for_each(|byte| self.push_bits(*byte, 8));
        }
    }

    /// The same for a number of bytes that is known here, in less time: a reader waits for the answer of a card.
    pub fn put<const COUNT: usize>(&mut self, bytes: &[u8; COUNT]) {
        if self.is_whole() {
            self.bytes.put(bytes);
        } else {
            self.extend(bytes);
        }
    }

    pub fn push_bit(&mut self, bit: bool) {
        let count = self.last.unwrap_or_default();
        if count == 0 {
            self.bytes.push(0);
        }
        if !self.is_cut()
            && let Some(byte) = self.bytes.last_mut()
        {
            *byte |= u8::from(bit) << count;
            self.last = (count < 7).then_some(count + 1);
        }
    }

    /// The lowest bits of a byte.
    pub fn push_bits(&mut self, bits: u8, count: u8) {
        (0..count.min(8)).for_each(|at| self.push_bit(bits >> at & 1 != 0));
    }

    /// A byte with the parity bit that it is to have. When that is not the odd one, the parity is part of what the frame
    /// says from then on, and the other bytes keep the odd one.
    pub fn push_with_parity(&mut self, byte: u8, parity: bool) {
        let at = self.bytes.len();
        self.own_parity(byte, parity);
        self.extend(&[byte]);
        if let (Parity::Own(own), false) = (&mut self.parity, self.bytes.is_cut()) {
            set(own, at, parity);
        }
    }

    /// Puts another byte and its parity bit in the place of one that is there. It says whether there is one.
    pub fn set_with_parity(&mut self, at: usize, byte: u8, parity: bool) -> bool {
        if at >= self.bits() / 8 {
            return false;
        }
        self.own_parity(byte, parity);
        if let Some(place) = self.bytes.get_mut(at) {
            *place = byte;
        }
        if let Parity::Own(own) = &mut self.parity {
            set(own, at, parity);
        }
        true
    }

    /// From here on the parity is part of what the frame says, if a byte with this bit makes it that.
    fn own_parity(&mut self, byte: u8, parity: bool) {
        if self.parity == Parity::Odd && parity != odd_parity(byte) {
            let mut own = [0; LONGEST_FRAME / 8];
            self.bytes.iter().enumerate().for_each(|(at, byte)| set(&mut own, at, odd_parity(*byte)));
            self.parity = Parity::Own(own);
        }
    }

    /// Its bytes. When it ends in the middle of one, the rest of that one is zeros.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// How many bits it has, without those of the parity.
    pub fn bits(&self) -> usize {
        self.bytes.len() * 8 - self.last.map_or(0, |count| usize::from(8 - count))
    }

    pub fn bit(&self, at: usize) -> Option<bool> {
        (at < self.bits()).then(|| self.bytes[at / 8] >> (at % 8) & 1 != 0)
    }

    /// Whether it has only whole bytes.
    pub fn is_whole(&self) -> bool {
        self.last.is_none()
    }

    /// Whether some parity bit is not the odd one, so that the radio has to send all of them as they are.
    pub fn has_own_parity(&self) -> bool {
        matches!(self.parity, Parity::Own(_))
    }

    /// The bit after a byte.
    pub fn parity(&self, at: usize) -> Option<bool> {
        let byte = self.bytes.get(at)?;
        Some(match &self.parity {
            Parity::Odd => odd_parity(*byte),
            Parity::Own(own) => own[at / 8] >> (at % 8) & 1 != 0,
        })
    }

    /// Whether more was put in than a frame can have. It is not to be sent.
    pub fn is_cut(&self) -> bool {
        self.bytes.is_cut()
    }

    /// For the driver: takes what was heard out of the radio, a parity bit that was checked and thrown away not
    /// counted. `read` gets the room for it. When there is none, it is not called and the frame [is cut](Self::is_cut).
    pub fn receive(&mut self, bits: usize, read: impl FnOnce(&mut [u8])) {
        self.clear();
        self.bytes.fill(bits.div_ceil(8), read);
        if !bits.is_multiple_of(8)
            && let Some(byte) = self.bytes.last_mut()
        {
            *byte &= (1 << (bits % 8)) - 1;
            self.last = Some((bits % 8) as u8);
        }
    }

    /// For the driver: what was heard with a parity bit after each byte. Fewer bits than that at the end have none.
    pub fn from_stream(stream: &[u8], bits: usize) -> Self {
        let bit = |at: usize| stream.get(at / 8).is_some_and(|byte| byte >> (at % 8) & 1 != 0);
        let mut frame = Self::new();
        for start in (0..bits / 9).map(|at| at * 9) {
            let byte = (0..8).fold(0, |byte, at| byte | u8::from(bit(start + at)) << at);
            frame.push_with_parity(byte, bit(start + 8));
        }
        (bits / 9 * 9..bits).for_each(|at| frame.push_bit(bit(at)));
        frame
    }

    /// For the driver: the bits to send with a parity bit after each byte. It says how many they are.
    pub fn to_stream(&self, stream: &mut [u8; LONGEST_STREAM]) -> usize {
        stream.fill(0);
        let mut length = 0;
        let mut push = |bit: Option<bool>| {
            stream[length / 8] |= u8::from(bit == Some(true)) << (length % 8);
            length += 1;
        };
        for at in 0..self.bits() {
            push(self.bit(at));
            if at % 8 == 7 {
                push(self.parity(at / 8));
            }
        }
        length
    }
}

/// The parity bit that a byte has in type A, where it says nothing of its own.
pub const fn odd_parity(byte: u8) -> bool {
    byte.count_ones().is_multiple_of(2)
}

fn set(bits: &mut [u8], at: usize, bit: bool) {
    bits[at / 8] = bits[at / 8] & !(1 << (at % 8)) | u8::from(bit) << (at % 8);
}
