// SPDX-License-Identifier: GPL-3.0-only

//! The certificate that goes with a new key, and the little of DER that it takes.

use oxiflipper_hash::sha256;

const SEQUENCE: u8 = 0x30;
const INTEGER: u8 = 0x02;
const BITS: u8 = 0x03;
const VERSION: u8 = 0xA0;
const SET: u8 = 0x31;
const OBJECT: u8 = 0x06;
/// A date with two digits for its year, and one with four.
const SHORT_DATE: u8 = 0x17;
const LONG_DATE: u8 = 0x18;
/// What a name is called by: `commonName`.
const COMMON_NAME: [u8; 3] = [0x55, 0x04, 0x03];

/// ECDSA with SHA-256.
const SIGNED_WITH: [u8; 12] = [0x30, 0x0A, 0x06, 0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02];

/// A key of P-256.
const KEY_KIND: [u8; 19] =
    [0x06, 0x07, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01, 0x06, 0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07];

/// The part of our certificate that is signed, up to the point of the key.
///
/// Every byte is as in the one that Google suggests for a key that has no certificate of its maker ("standard U2F
/// self-signed certificate", `u2f-tests/HID/U2FTest.cc` in `google/u2f-ref-code`). So it says nothing of the device but
/// that it is one of many.
const SIGNED_PART: &[u8] =
    b"\x30\x81\xB3\xA0\x03\x02\x01\x02\x02\x01\x01\x30\x0A\x06\x08\x2A\x86\x48\xCE\x3D\x04\x03\x02\
\x30\x0E\x31\x0C\x30\x0A\x06\x03\x55\x04\x0A\x0C\x03U2F\x30\x22\x18\x0F20000101000000Z\x18\x0F20991231235959Z\
\x30\x0E\x31\x0C\x30\x0A\x06\x03\x55\x04\x03\x13\x03U2F\x30\x59\x30\x13\x06\x07\x2A\x86\x48\xCE\x3D\x02\x01\
\x06\x08\x2A\x86\x48\xCE\x3D\x03\x01\x07\x03\x42\x00\x04";

/// Writes one thing after the other. What does not fit is only counted, and is found at the end.
pub(crate) struct Pen<'a> {
    room: &'a mut [u8],
    length: usize,
}

impl<'a> Pen<'a> {
    pub fn new(room: &'a mut [u8]) -> Self {
        Self { room, length: 0 }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        let end = self.length + bytes.len();
        if let Some(place) = self.room.get_mut(self.length..end) {
            place.copy_from_slice(bytes);
        }
        self.length = end;
    }

    /// What comes next, for whoever writes there on its own and then says how much it was.
    pub fn rest(&mut self) -> &mut [u8] {
        let from = self.length.min(self.room.len());
        &mut self.room[from..]
    }

    pub fn wrote(&mut self, length: usize) {
        self.length += length;
    }

    /// How long all of it is, if it did fit.
    pub fn finish(self) -> Option<usize> {
        (self.length <= self.room.len()).then_some(self.length)
    }
}

/// The digest that our certificate for this key is signed over.
pub(crate) fn digest(public: &[u8; 64]) -> [u8; 32] {
    sha256(&[SIGNED_PART, public])
}

/// Writes our own certificate for a key, signed with that same key.
pub(crate) fn write(pen: &mut Pen<'_>, public: &[u8; 64], signature: &[u8; 64]) {
    let signature = Signature::new(signature);
    let signature = signature.as_bytes();
    let length = SIGNED_PART.len() + public.len() + SIGNED_WITH.len() + 3 + signature.len();
    let [high, low] = (length as u16).to_be_bytes();
    let (short, long) = ([SEQUENCE, 0x81, low], [SEQUENCE, 0x82, high, low]);
    pen.write(if high == 0 { &short } else { &long });
    pen.write(SIGNED_PART);
    pen.write(public);
    pen.write(&SIGNED_WITH);
    pen.write(&[BITS, signature.len() as u8 + 1, 0]);
    pen.write(signature);
}

/// The key that a certificate is for: x and then y. None when it is no certificate, there is something after it, or its
/// key is of another kind.
pub(crate) fn public_key(certificate: &[u8]) -> Option<&[u8; 64]> {
    let mut whole = Der(certificate);
    let mut certificate = Der(whole.take(SEQUENCE)?);
    if !whole.0.is_empty() {
        return None;
    }
    let mut signed = Der(certificate.take(SEQUENCE)?);
    if signed.0.first() == Some(&VERSION) {
        signed.take(VERSION)?;
    }
    signed.take(INTEGER)?;
    // How it is signed, by whom, since when and until when, and for whom.
    for _ in 0..4 {
        signed.take(SEQUENCE)?;
    }
    let mut key = Der(signed.take(SEQUENCE)?);
    if key.take(SEQUENCE)? != KEY_KIND {
        return None;
    }
    let [0, 4, point @ ..] = key.take(BITS)? else { return None };
    point.try_into().ok()
}

/// What a certificate says about itself. Nothing checks that it is true.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct About<'a> {
    pub name: &'a str,
    /// The last day that it is good for: the year, the month and the day.
    pub until: (u16, u8, u8),
}

/// Reads the certificate at the start of these bytes. There may be anything after it.
pub fn about(certificate: &[u8]) -> Option<About<'_>> {
    let mut whole = Der(certificate);
    let mut parts = Der(whole.take(SEQUENCE)?);
    let mut signed = Der(parts.take(SEQUENCE)?);
    if signed.0.first() == Some(&VERSION) {
        signed.take(VERSION)?;
    }
    signed.take(INTEGER)?;
    // How it is signed, and by whom.
    signed.take(SEQUENCE)?;
    signed.take(SEQUENCE)?;
    let until = last_day(signed.take(SEQUENCE)?)?;
    let mut names = Der(signed.take(SEQUENCE)?);
    loop {
        let mut set = Der(names.take(SET)?);
        let mut name = Der(set.take(SEQUENCE)?);
        if name.take(OBJECT)? == COMMON_NAME {
            let kind = *name.0.first()?;
            return Some(About { name: str::from_utf8(name.take(kind)?).ok()?, until });
        }
    }
}

fn last_day(times: &[u8]) -> Option<(u16, u8, u8)> {
    let mut times = Der(times);
    times.take(*times.0.first()?)?;
    let is_short = times.0.first() == Some(&SHORT_DATE);
    let day = times.take(if is_short { SHORT_DATE } else { LONG_DATE })?;
    let number = |at: usize, count: usize| {
        let digits = day.get(at..at + count)?;
        digits.iter().try_fold(0_u16, |all, digit| Some(10 * all + char::from(*digit).to_digit(10)? as u16))
    };
    let (year, at) = if is_short {
        let year = number(0, 2)?;
        // X.509 says which century two digits are of.
        (if year < 50 { 2000 + year } else { 1900 + year }, 2)
    } else {
        (number(0, 4)?, 4)
    };
    let (month, day) = (number(at, 2)? as u8, number(at + 2, 2)? as u8);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((year, month, day))
}

struct Der<'a>(&'a [u8]);

impl<'a> Der<'a> {
    /// What is in the next element, if it is of this kind and whole.
    fn take(&mut self, kind: u8) -> Option<&'a [u8]> {
        let (length, rest) = match self.0 {
            [found, ..] if *found != kind => return None,
            [_, length @ ..=0x7F, rest @ ..] => (usize::from(*length), rest),
            [_, 0x81, length, rest @ ..] => (usize::from(*length), rest),
            [_, 0x82, high, low, rest @ ..] => (usize::from(u16::from_be_bytes([*high, *low])), rest),
            _ => return None,
        };
        let (content, rest) = rest.split_at_checked(length)?;
        self.0 = rest;
        Some(content)
    }
}

/// A signature as DER has it: two numbers with no zeros before them, but for the one that says that it is not negative.
pub(crate) struct Signature {
    bytes: [u8; Self::LONGEST],
    length: usize,
}

impl Signature {
    pub const LONGEST: usize = 72;

    pub fn new(numbers: &[u8; 64]) -> Self {
        let mut signature = Self { bytes: [0; Self::LONGEST], length: 0 };
        let mut pen = Pen::new(&mut signature.bytes[2..]);
        for number in numbers.as_chunks::<32>().0 {
            let zeros = number.iter().take_while(|byte| **byte == 0).count().min(31);
            let number = &number[zeros..];
            let sign = &[0][..usize::from(number[0] >> 7)];
            pen.write(&[INTEGER, (sign.len() + number.len()) as u8]);
            pen.write(sign);
            pen.write(number);
        }
        let length = pen.length;
        signature.bytes[..2].copy_from_slice(&[SEQUENCE, length as u8]);
        signature.length = length + 2;
        signature
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::Signature as Theirs;
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_signature_is_written_as_another_program_does(
            r in any::<[u8; 32]>(), s in any::<[u8; 32]>(), zeros in 0usize..31,
        ) {
            let mut numbers = [r, s].concat();
            numbers[..zeros].fill(0);
            let numbers: [u8; 64] = numbers.try_into().expect("they are two");
            let Ok(theirs) = Theirs::from_slice(&numbers) else { return Ok(()) };
            let (ours, theirs) = (Signature::new(&numbers), theirs.to_der());
            prop_assert_eq!(ours.as_bytes(), theirs.as_bytes());
        }

        /// A certificate comes from the card, so it can be anything.
        #[test]
        fn no_certificate_breaks_the_reader(
            at in 0usize..271, with in any::<u8>(), length in 0usize..300, junk in prop::collection::vec(any::<u8>(), 0..64),
        ) {
            let mut bytes = [0; 400];
            let mut pen = Pen::new(&mut bytes);
            write(&mut pen, &[7; 64], &[9; 64]);
            prop_assert_eq!(pen.finish(), Some(271));
            prop_assert_eq!(public_key(&bytes[..271]), Some(&[7; 64]));
            prop_assert_eq!(public_key(&bytes[..270]), None);
            bytes[at] = with;
            public_key(&bytes[..length]);
            public_key(&junk);
            about(&bytes[..length]);
            about(&junk);
        }
    }
}
