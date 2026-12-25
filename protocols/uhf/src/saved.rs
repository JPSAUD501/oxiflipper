// SPDX-License-Identifier: GPL-3.0-only

//! The tags that a person saved. All of them are in one file, each in a line with the key `Tag1`, `Tag2` and so on, and a
//! second file has how many there are. Neither has a header.
//!
//! The value of a line has a name, the code, the number of the chip, the two passwords, the memory, the control and the sum
//! of the code, with `:` between them.

use core::fmt;

use crate::tag::{Control, Epc, Passwords, Tag, Words};

pub const TAGS: &str = "/ext/apps_data/simultaneous_rfid_reader/Saved_EPCs.txt";
pub const INDEX: &str = "/ext/apps_data/simultaneous_rfid_reader/Index_File.txt";
/// The key of the only line of the second file.
pub const COUNT: &str = "Number of Tags";

/// How long a name can be. Upstream has no room for more.
pub const NAME: usize = 149;

/// What upstream writes for a bank that was not read, and for the control and the sum.
const NO_BANK: &str = "XXXXXXXX";
const NO_WORD: &str = "XXXX";

/// The key of the tag with this number. They begin with 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key(pub u32);

impl Key {
    /// Which one it is after another was deleted, as those behind it move up. None is the one that was deleted.
    pub const fn without(self, deleted: Self) -> Option<Self> {
        if self.0 == deleted.0 {
            None
        } else if self.0 > deleted.0 {
            Some(Self(self.0 - 1))
        } else {
            Some(self)
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Tag{}", self.0)
    }
}

/// Whether a name can be in the file, where `:` ends it.
pub fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= NAME && !name.contains([':', '\n', '\r'])
}

/// A line as it is in the file. Its text is the same line again, so that a new name leaves all else as it was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub epc: &'a str,
    pub tid: &'a str,
    pub passwords: &'a str,
    pub user: &'a str,
    pub control: &'a str,
    pub crc: &'a str,
}

impl<'a> Entry<'a> {
    /// Reads the value of a line. After a write through a Raspberry Pi, upstream leaves out the control and the sum, and then
    /// takes the memory for the sum.
    pub fn read(value: &'a str) -> Option<Self> {
        let mut parts = value.split(':');
        let mut part = || parts.next();
        let (name, epc, tid, passwords, user) = (part()?, part()?, part()?, part()?, part()?);
        let (control, crc) = (part().unwrap_or(NO_WORD), part().unwrap_or(NO_WORD));
        Some(Self { name, epc, tid, passwords, user, control, crc })
    }

    /// What it says about the tag. None when there is no code in it.
    pub fn tag(&self) -> Option<Tag> {
        let code = Words::of_digits(self.epc)?;
        let control = Words::<1>::of_digits(self.control).and_then(|word| word.bytes().first_chunk().copied());
        let password = |at: usize| u32::from_str_radix(self.passwords.get(at..at + 8)?, 16).ok();
        Some(Tag {
            epc: Epc::new(Control(control.map_or(0, u16::from_be_bytes)), code),
            strength: 0,
            tid: Words::of_digits(self.tid).unwrap_or_default(),
            user: Words::of_digits(self.user).unwrap_or_default(),
            passwords: password(0).zip(password(8)).map(|(kill, access)| Passwords { kill, access }),
        })
    }
}

impl fmt::Display for Entry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { name, epc, tid, passwords, user, control, crc } = self;
        write!(f, "{name}:{epc}:{tid}:{passwords}:{user}:{control}:{crc}")
    }
}

/// The value of a line for a tag that was read, or that changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct New<'a> {
    /// See [`is_name`].
    pub name: &'a str,
    pub tag: &'a Tag,
}

impl fmt::Display for New<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Tag { epc, tid, user, passwords, .. } = self.tag;
        write!(f, "{}:{}:", self.name, epc.code())?;
        bank(f, tid)?;
        match passwords {
            Some(passwords) => write!(f, ":{passwords}:")?,
            None => write!(f, ":{NO_BANK}:")?,
        }
        bank(f, user)?;
        write!(f, ":{:04X}:{:04X}", epc.control().0, epc.crc())
    }
}

fn bank(f: &mut fmt::Formatter<'_>, words: &Words<64>) -> fmt::Result {
    if words.count() == 0 { f.write_str(NO_BANK) } else { write!(f, "{words}") }
}
