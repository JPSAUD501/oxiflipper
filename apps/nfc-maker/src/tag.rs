// SPDX-License-Identifier: GPL-3.0-only

//! The tags that a message can go on, and their files.

use oxiflipper_kit::{Files, Over, Trouble};
use oxiflipper_ndef::wrapped;
use oxiflipper_nfc::{a::Uid, file};
use oxiflipper_type4::Container;
use oxiflipper_ultralight::{Card, Model};

/// The first page that is not about the tag itself.
const FIRST_PAGE: u16 = 4;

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
}

impl Tag {
    pub const ALL: [Self; 8] = [
        Self::Ntag203,
        Self::Ntag213,
        Self::Ntag215,
        Self::Ntag216,
        Self::NtagI2c1k,
        Self::NtagI2c2k,
        Self::Ntag413Dna,
        Self::Ntag424Dna,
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
        }
    }

    /// Beside others of the family.
    pub fn short_name(self) -> &'static str {
        self.name().trim_start_matches("NTAG").trim_start()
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
        }
    }

    /// None is one of Type 4, whose message is in a file of its own.
    const fn model(self) -> Option<Model> {
        match self {
            Self::Ntag203 => Some(Model::Ntag203),
            Self::Ntag213 => Some(Model::Ntag213),
            Self::Ntag215 => Some(Model::Ntag215),
            Self::Ntag216 => Some(Model::Ntag216),
            Self::NtagI2c1k => Some(Model::NtagI2c1k),
            Self::NtagI2c2k => Some(Model::NtagI2c2k),
            Self::Ntag413Dna | Self::Ntag424Dna => None,
        }
    }

    /// How much of its room a message of this length takes.
    pub const fn takes(self, message: usize) -> usize {
        match self.model() {
            // With the marks before and after it.
            Some(_) => message + if message < 0xFF { 3 } else { 5 },
            None => message,
        }
    }

    pub const fn has_room(self, message: usize) -> bool {
        self.takes(message) <= self.room()
    }

    /// The smallest one that people buy with room for this message.
    pub fn smallest(message: usize) -> Option<Self> {
        [Self::Ntag213, Self::Ntag215, Self::Ntag216, Self::NtagI2c2k].into_iter().find(|tag| tag.has_room(message))
    }

    /// Makes a new file with a new tag that has this message, which there has to be room for.
    pub fn save(self, files: &mut dyn Files, name: &str, uid: [u8; 7], message: &[u8]) -> Result<(), Trouble> {
        match self.model() {
            Some(model) => {
                let mut card = Card::new();
                card.renew(model, false, [0; 6]);
                card.set_uid(Uid::Seven(uid));
                let mut bytes = wrapped(message);
                for page in (FIRST_PAGE..).take(self.takes(message.len()).div_ceil(4)) {
                    card.set(page, [(); 4].map(|()| bytes.next().unwrap_or(0)));
                }
                let mut writer = file::save(&card);
                files.save(name, Over::Nothing, &mut |piece| writer.fill(piece))
            }
            None => {
                let mut memory = [0; Self::Ntag424Dna.room()];
                let mut tag = oxiflipper_type4::Tag::new(&mut memory);
                tag.renew([0; 6]);
                tag.identity.uid = Uid::Seven(uid);
                // The file has two bytes in front, for how long the message is.
                tag.container = Some(Container { size: self.room() as u16 + 2, ..Container::DEFAULT });
                tag.write_message(|memory| {
                    let length = message.len().min(memory.len());
                    memory[..length].copy_from_slice(&message[..length]);
                    length
                });
                let mut writer = file::save(&tag);
                files.save(name, Over::Nothing, &mut |piece| writer.fill(piece))
            }
        }
    }
}
