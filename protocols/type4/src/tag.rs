// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::a::{Identity, Uid};
use oxiflipper_nfc::blocks::Ats;
use oxiflipper_stays::Stays;

use crate::commands::LAST_START;
use crate::{Container, Version};

/// What a [`Tag`] knows besides the bytes of its message, for whoever keeps the two apart.
#[derive(Clone, Debug, Stays)]
pub struct Rest {
    pub identity: Identity,
    pub ats: Ats,
    pub version: Option<Version>,
    pub container: Option<Container>,
    length: u16,
    is_length_told: bool,
    known: u16,
}

/// All that is known of a card, with the message in memory that somebody lends to it.
#[derive(Debug)]
pub struct Tag<'a> {
    pub identity: Identity,
    pub ats: Ats,
    /// What the chip says about itself, if it is one of NXP.
    pub version: Option<Version>,
    /// None is when nothing is known but the chip, or nothing at all.
    pub container: Option<Container>,
    pub(crate) memory: &'a mut [u8],
    /// Of the message, as the card says it.
    pub(crate) length: u16,
    /// Without it nobody knows whether there is a message.
    pub(crate) is_length_told: bool,
    /// How much of its file is in the memory, which can be more than the message.
    pub(crate) known: u16,
}

impl<'a> Tag<'a> {
    /// One of which nothing is known. The memory has room for the longest message that can be read.
    pub fn new(memory: &'a mut [u8]) -> Self {
        Self {
            identity: Identity { uid: Uid::Seven([0; 7]), atqa: [0x03, 0x44], sak: 0x20 },
            ats: Ats::default(),
            version: None,
            container: None,
            memory,
            length: 0,
            is_length_told: false,
            known: 0,
        }
    }

    /// The tag of before, with the memory that it had.
    pub fn with(memory: &'a mut [u8], rest: Rest) -> Self {
        let Rest { identity, ats, version, container, length, is_length_told, known } = rest;
        let known = known.min(memory.len().min(u16::MAX.into()) as u16);
        Self { identity, ats, version, container, memory, length, is_length_told, known }
    }

    /// What has to be kept beside the memory.
    pub fn rest(&self) -> Rest {
        let Self { identity, ats, version, container, length, is_length_told, known, .. } = self;
        Rest {
            identity: *identity,
            ats: ats.clone(),
            version: *version,
            container: *container,
            length: *length,
            is_length_told: *is_length_told,
            known: *known,
        }
    }

    pub fn clear(&mut self) {
        (self.version, self.container) = (None, None);
        (self.length, self.is_length_told, self.known) = (0, false, 0);
    }

    pub fn is_empty(&self) -> bool {
        self.container.is_none() && self.version.is_none()
    }

    /// Makes it a new tag with no message, and a number of its own.
    pub fn renew(&mut self, random: [u8; 6]) {
        let [a, b, c, d, e, f] = random;
        self.clear();
        self.identity = Identity { uid: Uid::Seven([4, a, b, c, d, e, f]), atqa: [0x03, 0x44], sak: 0x20 };
        // Frames of 256 bytes, no other bit rate, 77 ms for an answer, and it takes numbers.
        self.ats = Ats::new(&[6, 0x78, 0x00, 0x81, 0x02, 0x80]).unwrap_or_default();
        self.container = Some(Container::DEFAULT);
        self.is_length_told = true;
    }

    /// The message, or the start of it when the rest is missing.
    pub fn message(&self) -> &[u8] {
        &self.memory[..self.known.min(self.length).into()]
    }

    /// How long the whole message is.
    pub fn length(&self) -> u16 {
        self.length
    }

    pub fn is_whole(&self) -> bool {
        self.container.is_some() && self.is_length_told && self.known >= self.length
    }

    /// Whether the message is longer than the room for it here, so that no reading gets all of it.
    pub fn is_cut(&self) -> bool {
        self.length > self.room()
    }

    /// How long a message can be here.
    pub fn room(&self) -> u16 {
        self.memory.len().min(usize::from(LAST_START - 2)) as u16
    }

    /// Lets something write a message, and takes as many bytes of it as that says.
    pub fn write_message(&mut self, write: impl FnOnce(&mut [u8]) -> usize) {
        let length = write(self.memory).min(self.room().into()) as u16;
        (self.length, self.is_length_told, self.known) = (length, true, length);
    }

    /// Keeps the next part of the message.
    pub(crate) fn keep(&mut self, bytes: &[u8]) {
        let end = (usize::from(self.known) + bytes.len()).min(self.length.min(self.room()).into());
        let place = &mut self.memory[usize::from(self.known)..end];
        place.copy_from_slice(&bytes[..place.len()]);
        self.known = end as u16;
    }

    /// Whether this is surely another card. One that begins with 08 makes up a number each time.
    pub(crate) fn is_other(&self, identity: &Identity) -> bool {
        let is_made_up = |uid| matches!(uid, Uid::Four([8, ..]));
        self.identity.uid != identity.uid && !(is_made_up(self.identity.uid) && is_made_up(identity.uid))
    }
}
