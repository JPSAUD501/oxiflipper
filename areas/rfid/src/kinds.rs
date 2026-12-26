// SPDX-License-Identifier: GPL-3.0-only

//! The table of card kinds, for a program that asks for `rfid.kinds`. It is made while this compiles, because a room
//! keeps no words of a part.

use oxiflipper_protocol::oxi::{RfidKindsResult, RfidKindsResultKind, RfidKindsResultNumber};
use oxiflipper_rfid::Protocol;
use oxiflipper_ui::{Both, Choice as _};

use crate::{
    Kind,
    card::{COUNTRY, FACILITY, ISSUE, NUMBER, REGION, VERSION},
};

type Number = (Both, u64);

/// How many kinds a program gets at a time.
const PAGE: usize = 4;

/// The [`numbers`](crate::card::numbers) of an empty card of each kind, with the most that each can be.
const fn typed(kind: Protocol) -> &'static [Number] {
    const BYTE: u64 = u8::MAX as u64;
    const HALF: u64 = u16::MAX as u64;
    const WORD: u64 = u32::MAX as u64;
    match kind {
        Protocol::Em4100
        | Protocol::Em4100Rf32
        | Protocol::Em4100Rf16
        | Protocol::Electra
        | Protocol::H10301
        | Protocol::Indala26
        | Protocol::HidProx
        | Protocol::Pyramid
        | Protocol::Paradox => &[(FACILITY, BYTE), (NUMBER, HALF)],
        Protocol::IoProx => &[(FACILITY, BYTE), (VERSION, BYTE), (NUMBER, HALF)],
        Protocol::Keri => &[(FACILITY, 0x1F), (NUMBER, 0x3F_FFFF)],
        Protocol::Gallagher => &[(REGION, 0xF), (FACILITY, HALF), (NUMBER, 0xFF_FFFF), (ISSUE, 0xF)],
        Protocol::FdxB => &[(COUNTRY, 0x3FF), (NUMBER, (1 << 38) - 1)],
        Protocol::Jablotron => &[(NUMBER, 9_999_999_999)],
        Protocol::Viking
        | Protocol::PacStanley
        | Protocol::Idteck
        | Protocol::InstaFob
        | Protocol::Nexwatch
        | Protocol::RadioKey => &[(NUMBER, WORD)],
        Protocol::Awid | Protocol::FdxA | Protocol::HidExtended | Protocol::GProx2 | Protocol::Noralsy => &[],
    }
}

static KINDS: [RfidKindsResultKind<'static>; Kind::ALL.len()] = {
    let mut kinds = [RfidKindsResultKind { name: "", maker: "", bytes: 0, numbers: 0 }; Kind::ALL.len()];
    let mut at = 0;
    while at < kinds.len() {
        let Kind(kind) = Kind::ALL[at];
        kinds[at] = RfidKindsResultKind {
            name: kind.name(),
            maker: match kind.manufacturer() {
                Some(maker) => maker,
                None => "",
            },
            bytes: kind.size() as u32,
            numbers: typed(kind).len() as u32,
        };
        at += 1;
    }
    kinds
};

/// Those of one kind after those of the one before it.
static NUMBERS: [RfidKindsResultNumber<'static>; before(Kind::ALL.len())] = {
    let mut numbers = [RfidKindsResultNumber { name: "", most: 0, most_high: 0 }; before(Kind::ALL.len())];
    let (mut at, mut next) = (0, 0);
    while at < Kind::ALL.len() {
        let of = typed(Kind::ALL[at].0);
        let mut one = 0;
        while one < of.len() {
            let (words, most) = of[one];
            numbers[next] =
                RfidKindsResultNumber { name: words.0, most: most as u32, most_high: (most >> 32) as u32 };
            (one, next) = (one + 1, next + 1);
        }
        at += 1;
    }
    numbers
};

/// How many numbers the kinds before this one have together.
const fn before(kind: usize) -> usize {
    let (mut at, mut count) = (0, 0);
    while at < kind {
        count += typed(Kind::ALL[at].0).len();
        at += 1;
    }
    count
}

/// The kinds from this one on, and how many there are in all.
pub(crate) fn page(from: u32) -> RfidKindsResult<'static> {
    let start = (from as usize).min(KINDS.len());
    let end = (start + PAGE).min(KINDS.len());
    RfidKindsResult {
        from,
        kinds: &KINDS[start..end],
        total: KINDS.len() as u32,
        numbers: &NUMBERS[before(start)..before(end)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::numbers;

    #[test]
    fn a_program_is_told_the_numbers_that_the_screens_ask_for() {
        for kind in Kind::ALL {
            let card = kind.blank().expect("each kind has an empty card");
            let of_card = numbers(&card).map(|number| (number.words, number.most));
            assert!(of_card.eq(typed(kind.0).iter().copied()), "{}", kind.key());
        }
    }
}
