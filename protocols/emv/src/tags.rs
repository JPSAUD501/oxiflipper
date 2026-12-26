// SPDX-License-Identifier: GPL-3.0-only

//! The two ways in which these cards write things down: a tag, a length and a value, or a list of tags and lengths whose
//! values come somewhere else. The tags are those of EMV Book 3, annex A, and of Book B for contactless.

pub const ENTRY: u32 = 0x61;
pub const APPLICATION: u32 = 0x4F;
pub const LABEL: u32 = 0x50;
pub const PRIORITY: u32 = 0x87;
pub const NAME: u32 = 0x9F12;
/// What the card wants to know before it says where its files are.
pub const OPTIONS: u32 = 0x9F38;
/// The answer to that without tags: the profile, and where the files are.
pub const PLAIN_ANSWER: u32 = 0x80;
pub const PROFILE: u32 = 0x82;
pub const FILES: u32 = 0x94;
pub const TRACK_2: u32 = 0x57;
/// The same, of a card that acts as one with a magnetic stripe.
pub const TRACK_2_OF_STRIPE: u32 = 0x9F6B;
pub const NUMBER: u32 = 0x5A;
pub const HOLDER: u32 = 0x5F20;
pub const EXPIRES: u32 = 0x5F24;
pub const EFFECTIVE: u32 = 0x5F25;
pub const COUNTRY: u32 = 0x5F28;
pub const CURRENCY: u32 = 0x9F42;
pub const COUNTER: u32 = 0x9F36;
pub const LAST_ONLINE: u32 = 0x9F13;
pub const PIN_TRIES: u32 = 0x9F17;
/// Which file has the payments, and how many there can be.
pub const LOG: u32 = 0x9F4D;
pub const LOG_FORMAT: u32 = 0x9F4F;

pub const AMOUNT: u32 = 0x9F02;
pub const PAYMENT_CURRENCY: u32 = 0x5F2A;
pub const TERMINAL_COUNTRY: u32 = 0x9F1A;
pub const DATE: u32 = 0x9A;
pub const TIME: u32 = 0x9F21;

/// What a terminal says about itself and the payment, byte for byte as Momentum does. A tag that is not here is zeros,
/// as the standard has it for what a terminal does not know.
pub const TERMINAL: [(u32, &[u8]); 9] = [
    (0x9F59, &[0xC8, 0x80, 0x00]),
    (0x9F58, &[0x01]),
    // Contactless, with everything that a card may ask for.
    (0x9F66, &[0x79, 0x00, 0x40, 0x80]),
    (0x9F40, &[0x79, 0x00, 0x40, 0x80]),
    (AMOUNT, &[0x00, 0x00, 0x00, 0x10, 0x00, 0x00]),
    (TERMINAL_COUNTRY, &[0x01, 0x24]),
    (PAYMENT_CURRENCY, &[0x01, 0x24]),
    (DATE, &[0x19, 0x01, 0x01]),
    // The number that a terminal makes up. Nobody checks what comes of it, so it can be the same every time.
    (0x9F37, &[0x82, 0x3D, 0xDE, 0x7A]),
];

/// Goes through tags with values, into those that have more of them inside. It ends where something does not add up.
#[derive(Clone, Debug)]
pub struct Values<'a>(pub &'a [u8]);

impl<'a> Iterator for Values<'a> {
    type Item = (u32, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        // Between two there may be zeros that mean nothing.
        while let [0, rest @ ..] = self.0 {
            self.0 = rest;
        }
        let has_more_inside = self.0.first()? & 0x20 != 0;
        let (tag, length, rest) = tag_and_length(self.0)?;
        let (value, after) = rest.split_at_checked(length)?;
        self.0 = if has_more_inside { rest } else { after };
        Some((tag, value))
    }
}

/// Goes through tags with the lengths of values that are somewhere else.
#[derive(Clone, Debug)]
pub struct Lengths<'a>(pub &'a [u8]);

impl Iterator for Lengths<'_> {
    type Item = (u32, usize);

    fn next(&mut self) -> Option<Self::Item> {
        let (tag, length, rest) = tag_and_length(self.0)?;
        self.0 = rest;
        Some((tag, length))
    }
}

fn tag_and_length(bytes: &[u8]) -> Option<(u32, usize, &[u8])> {
    let (first, mut rest) = bytes.split_first()?;
    let mut tag = u32::from(*first);
    if first & 0x1F == 0x1F {
        loop {
            let (next, after) = rest.split_first()?;
            tag = tag << 8 | u32::from(*next);
            rest = after;
            if next & 0x80 == 0 {
                break;
            }
        }
    }
    let (first, rest) = rest.split_first()?;
    let (length, rest) = match (first, rest) {
        (0..=0x7F, rest) => (usize::from(*first), rest),
        (0x81, [length, rest @ ..]) => (usize::from(*length), rest),
        (0x82, [high, low, rest @ ..]) => (usize::from(u16::from_be_bytes([*high, *low])), rest),
        _ => return None,
    };
    Some((tag, length, rest))
}
