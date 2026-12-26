// SPDX-License-Identifier: GPL-3.0-only

//! The tags that a message can go on, and their files.

use oxiflipper_kit::{Files, Over, Trouble};
use oxiflipper_ndef::wrapped;
use oxiflipper_nfc::{a::Uid, file};
use oxiflipper_slix::{self as slix, COUNTER, NXP, Saving};
use oxiflipper_type4::Container;
use oxiflipper_ultralight::{Card, Model};

/// The first page that is not about the tag itself.
const FIRST_PAGE: u16 = 4;
/// How many bytes a block of a SLIX has.
const BLOCK: usize = 4;
/// What the largest SLIX takes in memory, where a block has two bytes more.
const LARGEST_SLIX: usize = (COUNTER as usize + 1) * (BLOCK + 2);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tag {
    Ntag203,
    Ntag213,
    Ntag215,
    Ntag216,
    NtagI2c1k,
    NtagI2c2k,
    Ntag413Dna,
    Ntag424Dna,
    MifareDesfire,
    /// Any card that has a file for a message.
    Type4,
    Slix,
    SlixS,
    SlixL,
    Slix2,
}

enum Family {
    Ntag(Model),
    /// The message is in a file of its own.
    Type4,
    Slix(slix::Model),
}

/// The number that the new tag gets. That of a SLIX is longer and says which SLIX it is, so there is one of each kind.
#[derive(Clone, Copy, Default, Debug)]
pub struct Numbers {
    pub short: [u8; 7],
    pub slix: [u8; 8],
}

impl Tag {
    pub const ALL: [Self; 14] = [
        Self::Ntag203,
        Self::Ntag213,
        Self::Ntag215,
        Self::Ntag216,
        Self::NtagI2c1k,
        Self::NtagI2c2k,
        Self::Ntag413Dna,
        Self::Ntag424Dna,
        Self::MifareDesfire,
        Self::Type4,
        Self::Slix,
        Self::SlixS,
        Self::SlixL,
        Self::Slix2,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Ntag203 => "NTAG203",
            Self::Ntag213 => "NTAG213",
            Self::Ntag215 => "NTAG215",
            Self::Ntag216 => "NTAG216",
            Self::NtagI2c1k => "NTAG I2C 1K",
            Self::NtagI2c2k => "NTAG I2C 2K",
            Self::Ntag413Dna => "NTAG 413 DNA",
            Self::Ntag424Dna => "NTAG 424 DNA",
            Self::MifareDesfire => "DESFire",
            Self::Type4 => "Type 4 Tag",
            Self::Slix => slix::Model::Slix.name(),
            Self::SlixS => slix::Model::SlixS.name(),
            Self::SlixL => slix::Model::SlixL.name(),
            Self::Slix2 => slix::Model::Slix2.name(),
        }
    }

    /// As much of it as the narrow display has room for beside a number.
    pub fn short_name(self) -> &'static str {
        match self {
            Self::Type4 => "Type 4",
            _ => self.name().trim_start_matches("NTAG "),
        }
    }

    /// In bytes.
    pub const fn room(self) -> usize {
        match self {
            Self::Ntag203 | Self::Ntag213 => 144,
            Self::Ntag215 => 496,
            Self::Ntag216 | Self::NtagI2c1k => 872,
            Self::NtagI2c2k => 1872,
            Self::Ntag413Dna => 126,
            Self::Ntag424Dna => 254,
            Self::MifareDesfire | Self::Type4 => Container::DEFAULT.room() as usize,
            // The first block says how much room there is.
            Self::Slix | Self::SlixS | Self::SlixL | Self::Slix2 => (self.blocks() as usize - 1) * BLOCK,
        }
    }

    /// Those of a SLIX that keep what is written to them. The last one of a SLIX2 counts.
    const fn blocks(self) -> u16 {
        match self {
            Self::Slix => 28,
            Self::SlixS => 40,
            Self::SlixL => 8,
            Self::Slix2 => COUNTER,
            _ => 0,
        }
    }

    const fn family(self) -> Family {
        match self {
            Self::Ntag203 => Family::Ntag(Model::Ntag203),
            Self::Ntag213 => Family::Ntag(Model::Ntag213),
            Self::Ntag215 => Family::Ntag(Model::Ntag215),
            Self::Ntag216 => Family::Ntag(Model::Ntag216),
            Self::NtagI2c1k => Family::Ntag(Model::NtagI2c1k),
            Self::NtagI2c2k => Family::Ntag(Model::NtagI2c2k),
            Self::Ntag413Dna | Self::Ntag424Dna | Self::MifareDesfire | Self::Type4 => Family::Type4,
            Self::Slix => Family::Slix(slix::Model::Slix),
            Self::SlixS => Family::Slix(slix::Model::SlixS),
            Self::SlixL => Family::Slix(slix::Model::SlixL),
            Self::Slix2 => Family::Slix(slix::Model::Slix2),
        }
    }

    /// How much of its room a message of this length takes.
    pub const fn takes(self, message: usize) -> usize {
        match self.family() {
            // With the marks before and after it.
            Family::Ntag(_) | Family::Slix(_) => message + if message < 0xFF { 3 } else { 5 },
            Family::Type4 => message,
        }
    }

    pub const fn has_room(self, message: usize) -> bool {
        self.takes(message) <= self.room()
    }

    /// The smallest one that people buy with room for this message.
    pub fn smallest(message: usize) -> Option<Self> {
        [Self::Ntag213, Self::Ntag215, Self::Ntag216, Self::NtagI2c2k].into_iter().find(|tag| tag.has_room(message))
    }

    /// How a number begins that makes a tag this SLIX. None is that the number does not say what tag it is.
    pub const fn start(self) -> Option<[u8; 4]> {
        match self.family() {
            Family::Slix(slix::Model::Slix) => Some([0xE0, NXP, 0x01, 0x10]),
            Family::Slix(slix::Model::SlixS) => Some([0xE0, NXP, 0x02, 0x00]),
            Family::Slix(slix::Model::SlixL) => Some([0xE0, NXP, 0x03, 0x00]),
            Family::Slix(slix::Model::Slix2) => Some([0xE0, NXP, 0x01, 0x08]),
            Family::Ntag(_) | Family::Type4 => None,
        }
    }

    fn is_number(self, number: [u8; 8]) -> bool {
        matches!(self.family(), Family::Slix(model) if number[0] == 0xE0 && slix::Model::of(number) == Some(model))
    }

    /// Makes a new file with a new tag that has the message at the start of this memory, which there has to be room for.
    pub fn save(
        self,
        files: &mut dyn Files,
        name: &str,
        mut numbers: Numbers,
        memory: &mut [u8],
        length: usize,
    ) -> Result<(), Trouble> {
        numbers.fit(self);
        match self.family() {
            Family::Ntag(model) => {
                let mut bytes = wrapped(&memory[..length]);
                let mut card = Card::new();
                card.renew(model, false, [0; 6]);
                card.set_uid(Uid::Seven(numbers.short));
                for page in (FIRST_PAGE..).take(self.takes(length).div_ceil(4)) {
                    card.set(page, [(); 4].map(|()| bytes.next().unwrap_or(0)));
                }
                let mut writer = file::save(&card);
                files.save(name, Over::Nothing, &mut |piece| writer.fill(piece))
            }
            Family::Type4 => {
                let mut tag = oxiflipper_type4::Tag::new(memory);
                tag.renew([0; 6]);
                tag.identity.uid = Uid::Seven(numbers.short);
                // The file has two bytes in front, for how long the message is.
                tag.container = Some(Container { size: self.room() as u16 + 2, ..Container::DEFAULT });
                tag.write_message(|_| length);
                let mut writer = file::save(&tag);
                files.save(name, Over::Nothing, &mut |piece| writer.fill(piece))
            }
            Family::Slix(model) => {
                let mut bytes = wrapped(&memory[..length]);
                let mut card = oxiflipper_iso15693::Card::<[u8; LARGEST_SLIX]>::new();
                let all = if model == slix::Model::Slix2 { COUNTER + 1 } else { self.blocks() };
                card.format(all, BLOCK as u8);
                card.uid = numbers.slix;
                (card.dsfid, card.afi, card.ic) = (Some(0), Some(0), Some(0));
                for block in 0..all {
                    // Anyone reads and writes it, and it can be asked for many blocks at once. The room is in eights.
                    let bytes = match block {
                        0 => [0xE1, 0x40, (usize::from(self.blocks()) * BLOCK / 8) as u8, 0x01],
                        _ => [(); BLOCK].map(|()| bytes.next().unwrap_or(0)),
                    };
                    card.write(block, &bytes);
                }
                let slix = slix::Slix::new();
                let saving = Saving::new(&card, &slix).ok_or(Trouble::Damaged)?;
                let mut writer = file::save(&saving);
                files.save(name, Over::Nothing, &mut |piece| writer.fill(piece))
            }
        }
    }
}

impl Numbers {
    /// The one that this tag gets.
    pub fn of(&self, tag: Option<Tag>) -> &[u8] {
        if tag.and_then(Tag::start).is_some() { &self.slix } else { &self.short }
    }

    /// Another tag was chosen, and a number that makes it something else begins in another way now.
    pub fn fit(&mut self, tag: Tag) {
        if let Some(start) = tag.start().filter(|_| !tag.is_number(self.slix)) {
            self.slix[..start.len()].copy_from_slice(&start);
        }
    }

    /// Whether this tag can have the number. It is only taken then.
    pub fn set(&mut self, tag: Option<Tag>, bytes: &[u8]) -> bool {
        match tag.filter(|tag| tag.start().is_some()) {
            Some(tag) => bytes.try_into().is_ok_and(|number| {
                let is_one = tag.is_number(number);
                self.slix = if is_one { number } else { self.slix };
                is_one
            }),
            None => bytes.try_into().map(|number| self.short = number).is_ok(),
        }
    }
}
