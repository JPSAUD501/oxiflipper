// SPDX-License-Identifier: GPL-3.0-only

//! The signature that NXP puts into an Ultralight EV1, an NTAG21x or an ICODE SLIX2 when it makes one.
//!
//! It is one of ECDSA on the curve secp128r1, over the number of the tag as it is, without a hash. So it says that NXP
//! signed this number, and nothing more: whoever copies the number can copy the signature with it, and what is written
//! in the tag is not signed at all.
//!
//! Checking one takes the chip about 830,000 instructions, so a [`Check`] is done in pieces, and others have their turn
//! between them.

#![no_std]
#![forbid(unsafe_code)]

mod curve;
mod field;

use curve::{Point, Search};
use field::number;

/// Which tags a key is for. The keys are public: NXP gives them in its application notes AN11341 for the Ultralight EV1
/// and AN11350 for the NTAG21x, and in its app TagInfo for the ICODE. Proxmark3 has all three, and the signatures of
/// real tags are right with them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tags {
    UltralightEv1,
    Ntag21x,
    Icode,
}

impl Tags {
    const fn key(self) -> Point {
        let [x, y] = match self {
            Self::UltralightEv1 => [0x90933BDC_D6E99B4E_255E3DA5_5389A827, 0x564E1171_8E017292_FAF23226_A96614B8],
            Self::Ntag21x => [0x494E1A38_6D3D3CFE_3DC10E5D_E68A499B, 0x1C202DB5_B132393E_89ED19FE_5BE8BC61],
            Self::Icode => [0x8878A2A2_D3EEC336_B4F261A0_82BD71F9, 0xBE11C4E2_E896648B_32EFA59C_EA6E59F0],
        };
        Point::new(x, y)
    }
}

/// Whether NXP signed the number of a tag. One that is not right is not always one that somebody made up: NXP has more
/// keys than these.
pub struct Check(Option<Search>);

impl Check {
    /// The number is as people write it, with 04 first for NXP or E0 first for an ICODE.
    pub fn new(tags: Tags, uid: &[u8], signature: &[u8; 32]) -> Self {
        let more = |all: u128, byte: &u8| all << 8 | u128::from(*byte);
        let uid = match tags {
            // It signs what goes through the air, and there the last byte of this number goes first.
            Tags::Icode => uid.iter().rev().fold(0, more),
            Tags::UltralightEv1 | Tags::Ntag21x => uid.iter().fold(0, more),
        };
        let (r, s) = signature.split_at(16);
        let [r, s] = [r, s].map(|half| number(half.iter().fold(0, more)));
        Self(Search::new(&tags.key(), &number(uid), &r, &s))
    }

    /// Does the next piece, an eighth of the work, and says whether the signature is right once it knows.
    pub fn go_on(&mut self) -> Option<bool> {
        self.0.as_mut().map_or(Some(false), |search| search.go_on(16))
    }
}
