// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;
use core::fmt::{self, Write};

use oxiflipper_bluetooth::Name;
use oxiflipper_files::{Part, parts};
use oxiflipper_hash::sha256;

use crate::base64::{Base64, decode};
use crate::{Battery, Tag};

/// The key that a tag of Apple's network shows: the number x of a point of the curve P-224.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct PublicKey(pub [u8; 28]);

/// What the owner needs to read where the tag was. The device does not need it.
#[derive(Clone, PartialEq, Eq)]
pub struct PrivateKey([u8; 28]);

/// A new tag, and the secret that finds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pair {
    private: PrivateKey,
    public: PublicKey,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyFault {
    NotBase64,
    /// A key has 28 bytes, and this has another number of them.
    Length(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyFileFault {
    /// No line of it has a public key.
    NoKey,
    /// It does, on this line, and it is none.
    Key { line: u32, fault: KeyFault },
}

/// What of a new key goes in its file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Contents {
    /// With the private key, for the program on the computer that finds the tag.
    Whole,
    /// Only what the device needs and what is typed by hand.
    Public,
}

/// How many private keys there are on the curve, and one more.
const ORDER: [u8; 28] = [
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x16, 0xA2, 0xE0, 0xB8, 0xF0,
    0x3E, 0x13, 0xDD, 0x29, 0x45, 0x5C, 0x5C, 0x2A, 0x3D,
];

/// Room for the name of a file: what the person wrote, the address and `.keys`.
pub const LONGEST_KEY_NAME: usize = 64;

impl PublicKey {
    pub fn read(text: &str) -> Result<Self, KeyFault> {
        match decode(text.trim_ascii()) {
            Some((bytes, 28)) => Ok(Self(bytes)),
            Some((_, length)) => Err(KeyFault::Length(length)),
            None => Err(KeyFault::NotBase64),
        }
    }

    /// The one that this part of a `.keys` file of OpenHaystack, macless-haystack or upstream's script has, if it has one.
    /// A file may have several, for a tag that changes its key from time to time. The private key is not looked at.
    pub fn in_part(part: &Part<'_>) -> Option<Result<Self, KeyFileFault>> {
        let field = part.field.filter(|field| matches!(field.key, "Public key" | "Advertisement key"))?;
        let key = field.value.text().map_err(|_| KeyFault::NotBase64).and_then(Self::read);
        Some(key.map_err(|fault| KeyFileFault::Key { line: part.place.line, fault }))
    }

    /// The first one in such a file. The beginning of the text is enough, up to the end of that line.
    pub fn in_file(text: &[u8]) -> Result<Self, KeyFileFault> {
        // The first one ends the reading, whether it is good or not.
        let found = parts(text, |part| Self::in_part(&part).map_or(Ok(()), Err));
        found.err().unwrap_or(Err(KeyFileFault::NoKey))
    }

    /// The name that the network has for the key.
    pub fn hash(&self) -> [u8; 32] {
        sha256(&[&self.0])
    }
}

impl PrivateKey {
    /// From bytes that nobody can guess. None when they are no key of this curve, and then others are needed.
    pub fn new(random: [u8; 28]) -> Option<Self> {
        (random != [0; 28] && random < ORDER).then_some(Self(random))
    }

    /// For the unit that does the sum.
    pub const fn bytes(&self) -> &[u8; 28] {
        &self.0
    }
}

impl fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrivateKey(..)")
    }
}

impl Pair {
    /// The public key is the number x of the private key times the base of the curve. None when the programs that look for
    /// the tag could not keep it: they name a file after the start of its hash, which then has a slash.
    pub fn new(private: PrivateKey, public: PublicKey) -> Option<Self> {
        let mut start = Name::<8>::EMPTY;
        write!(NameWriter(&mut start), "{}", Base64(&public.hash()[..6])).ok()?;
        let has_slash = start.as_str().bytes().take(7).any(|digit| digit == b'/');
        (!has_slash).then_some(Self { private, public })
    }

    pub const fn public(&self) -> &PublicKey {
        &self.public
    }

    /// Such as `keys_c15e0977ab20.keys`, or only the address when the person gave no name.
    pub fn file_name(&self, name: &str) -> Name<LONGEST_KEY_NAME> {
        const REST: usize = "_c15e0977ab20.keys".len();
        let name = name.get(..name.floor_char_boundary(LONGEST_KEY_NAME - REST)).unwrap_or(name);
        let mut file = Name::new(name);
        if !name.is_empty() {
            file.push("_");
        }
        // There is room for all of it.
        let _ = write!(NameWriter(&mut file), "{}.keys", Hex(&Tag::of_key(&self.public).address().0));
        file
    }

    /// Writes the file, with the lines that upstream's script writes.
    pub fn write(&self, contents: Contents, out: &mut impl Write) -> fmt::Result {
        let is_whole = contents == Contents::Whole;
        let tag = Tag::of_key(&self.public);
        if is_whole {
            writeln!(out, "Private key: {}", Base64(&self.private.0))?;
        }
        writeln!(out, "Public key: {}", Base64(&self.public.0))?;
        writeln!(out, "Hashed adv key: {}", Base64(&self.public.hash()))?;
        if is_whole {
            writeln!(out, "Private key (Hex): {}", Hex(&self.private.0))?;
        }
        writeln!(out, "Public key (Hex): {}", Hex(&self.public.0))?;
        writeln!(out, "MAC: {}", Hex(&tag.address().0))?;
        writeln!(out, "Payload: {}", Hex(&tag.data_with(Battery::Full)))
    }
}

struct Hex<'a>(&'a [u8]);

impl fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

struct NameWriter<'a, const N: usize>(&'a mut Name<N>);

impl<const N: usize> Write for NameWriter<'_, N> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.push(text);
        Ok(())
    }
}
