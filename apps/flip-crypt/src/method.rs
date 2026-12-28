// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::LONGEST;
use zeroize::Zeroizing;

/// All that can be done with a text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Aes128,
    Affine,
    Atbash,
    Baconian,
    Beaufort,
    Caesar,
    Playfair,
    Polybius,
    Porta,
    RailFence,
    Rc4,
    Rot13,
    Scytale,
    Vigenere,
    Blake2s,
    Fnv1a,
    Md2,
    Md5,
    Murmur3,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
    SipHash,
    XxHash64,
    Base32,
    Base58,
    Base64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Ciphers,
    Hashes,
    Encodings,
}

/// To the secret, the hash or the code, or from it back to the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    To,
    From,
}

impl Way {
    pub const fn other(self) -> Self {
        match self {
            Self::To => Self::From,
            Self::From => Self::To,
        }
    }
}

/// Something that a method has to know besides the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Number(Number),
    Phrase(Phrase),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Number {
    /// How far Caesar goes in the alphabet.
    Shift,
    /// What Affine multiplies with.
    Factor,
    /// What Affine adds.
    Addend,
    /// The rows of the fence.
    Rails,
    /// How many letters go around the rod.
    Turns,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phrase {
    /// Only its letters count.
    Word,
    /// Any text.
    Secret,
    /// Any text of 16 bytes.
    Sixteen,
}

/// What the person chose, for all the methods that have the same kind of key. So one word can be tried in each of them.
pub struct Keys {
    numbers: [u8; 5],
    word: Hidden,
    secret: Hidden,
}

/// A key as it was typed. It is wiped when another one takes its place, and as the app closes.
pub struct Hidden {
    bytes: Zeroizing<[u8; 4 * LONGEST]>,
    length: usize,
}

impl Hidden {
    fn new() -> Self {
        Self { bytes: Zeroizing::new([0; 4 * LONGEST]), length: 0 }
    }

    /// The keyboard gives no more than there is room for.
    fn set(&mut self, text: &str) {
        self.bytes.fill(0);
        self.length = text.len().min(self.bytes.len());
        self.bytes.iter_mut().zip(text.bytes()).for_each(|(place, byte)| *place = byte);
    }

    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }
}

impl Group {
    pub const ALL: [Self; 3] = [Self::Ciphers, Self::Hashes, Self::Encodings];

    /// In the order of Momentum's app.
    pub const fn methods(self) -> &'static [Method] {
        use Method::*;
        match self {
            Self::Ciphers => &[
                Aes128, Affine, Atbash, Baconian, Beaufort, Caesar, Playfair, Polybius, Porta, RailFence, Rc4, Rot13,
                Scytale, Vigenere,
            ],
            Self::Hashes => {
                &[Blake2s, Fnv1a, Md2, Md5, Murmur3, Sha1, Sha224, Sha256, Sha384, Sha512, SipHash, XxHash64]
            }
            Self::Encodings => &[Base32, Base58, Base64],
        }
    }

    /// There is no way back from a hash.
    pub const fn ways(self) -> &'static [Way] {
        match self {
            Self::Hashes => &[Way::To],
            Self::Ciphers | Self::Encodings => &[Way::To, Way::From],
        }
    }
}

impl Method {
    pub fn group(self) -> Group {
        Group::ALL.into_iter().find(|group| group.methods().contains(&self)).unwrap_or(Group::Ciphers)
    }

    pub const fn keys(self) -> &'static [Key] {
        match self {
            Self::Aes128 | Self::SipHash => &[Key::Phrase(Phrase::Sixteen)],
            Self::Affine => &[Key::Number(Number::Factor), Key::Number(Number::Addend)],
            Self::Beaufort | Self::Playfair | Self::Porta | Self::Vigenere => &[Key::Phrase(Phrase::Word)],
            Self::Caesar => &[Key::Number(Number::Shift)],
            Self::RailFence => &[Key::Number(Number::Rails)],
            Self::Rc4 => &[Key::Phrase(Phrase::Secret)],
            Self::Scytale => &[Key::Number(Number::Turns)],
            _ => &[],
        }
    }
}

impl Number {
    /// As far as Momentum's app goes. A fence with one row and a rod with one letter around it change nothing, and it
    /// refuses them after they were chosen.
    fn takes(self, number: u8) -> bool {
        match self {
            Self::Shift => (1..=26).contains(&number),
            // With another one, two letters become the same.
            Self::Factor => number <= 25 && number % 2 == 1 && number != 13,
            Self::Addend => number <= 30,
            Self::Rails => (2..=26).contains(&number),
            Self::Turns => (2..=9).contains(&number),
        }
    }
}

impl Default for Keys {
    fn default() -> Self {
        Self { numbers: [3, 5, 8, 3, 3], word: Hidden::new(), secret: Hidden::new() }
    }
}

impl Keys {
    pub const fn number(&self, number: Number) -> u8 {
        self.numbers[number as usize]
    }

    /// The next one, or the one before. After the last comes the first.
    pub fn step(&mut self, number: Number, is_back: bool) {
        let place = &mut self.numbers[number as usize];
        loop {
            *place = if is_back { place.wrapping_sub(1) } else { place.wrapping_add(1) };
            if number.takes(*place) {
                return;
            }
        }
    }

    pub const fn phrase(&self, phrase: Phrase) -> &Hidden {
        match phrase {
            Phrase::Word => &self.word,
            Phrase::Secret | Phrase::Sixteen => &self.secret,
        }
    }

    pub fn set_phrase(&mut self, phrase: Phrase, text: &str) {
        match phrase {
            Phrase::Word => self.word.set(text),
            Phrase::Secret | Phrase::Sixteen => self.secret.set(text),
        }
    }
}
