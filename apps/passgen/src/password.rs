// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Random;

pub const LONGEST: u8 = 16;

/// Which letters a password is made of. Each one after the first is harder to guess than the one before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Digits,
    Lowercase,
    LowercaseAndDigits,
    LettersAndDigits,
    All,
}

impl Kind {
    pub const ALL: [Self; 5] =
        [Self::Digits, Self::Lowercase, Self::LowercaseAndDigits, Self::LettersAndDigits, Self::All];

    /// An example says it in any language.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Digits => "1234",
            Self::Lowercase => "abcd",
            Self::LowercaseAndDigits => "ab12",
            Self::LettersAndDigits => "Ab12",
            Self::All => "Ab1#",
        }
    }

    const fn letters(self) -> &'static [u8] {
        match self {
            Self::Digits => b"0123456789",
            Self::Lowercase => b"abcdefghijklmnopqrstuvwxyz",
            Self::LowercaseAndDigits => b"abcdefghijklmnopqrstuvwxyz0123456789",
            Self::LettersAndDigits => b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
            Self::All => b"!#$%^&*.-_ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
        }
    }

    /// The letter for a random byte. None is for the bytes over the last whole round of the letters: with them the
    /// first letters would come up more often than the others.
    pub fn letter(self, byte: u8) -> Option<u8> {
        let letters = self.letters();
        let rounds = 256 / letters.len() * letters.len();
        let byte = usize::from(byte);
        (byte < rounds).then(|| letters[byte % letters.len()])
    }

    /// The next one, or the one before. None is past the end.
    pub fn step(self, forward: bool) -> Option<Self> {
        let at = self as usize;
        let at = if forward { at + 1 } else { at.checked_sub(1)? };
        Self::ALL.get(at).copied()
    }
}

pub struct Password {
    letters: [u8; LONGEST as usize],
    length: u8,
}

impl Password {
    /// `length` is at most [`LONGEST`].
    pub fn new(kind: Kind, length: u8, random: &mut Random) -> Self {
        let mut password = Self { letters: [0; LONGEST as usize], length: length.min(LONGEST) };
        for place in &mut password.letters[..usize::from(length.min(LONGEST))] {
            *place = loop {
                if let Some(letter) = kind.letter(byte(random)) {
                    break letter;
                }
            };
        }
        password
    }

    pub fn text(&self) -> &str {
        str::from_utf8(&self.letters[..usize::from(self.length)]).unwrap_or_default()
    }

    /// Nothing of it stays in the memory for the next app.
    pub fn forget(&mut self) {
        self.letters.fill(0);
        self.length = 0;
        // Nobody reads it after this, so without a reader the compiler may leave the zeros out.
        core::hint::black_box(&self.letters);
    }
}

/// Every random number of this app comes from here. What is there today is for games: it goes on from 32 bits, so
/// there are at most four billion passwords of each kind and length, and who has seen a few of them can work out the
/// next one. This app is not for a person until the kit gives the random bytes of the chip, and then only this
/// function changes.
fn byte(random: &mut Random) -> u8 {
    random.below(256) as u8
}
