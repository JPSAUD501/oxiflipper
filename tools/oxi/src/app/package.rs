// SPDX-License-Identifier: GPL-3.0-only

//! The file of an app, read by the same code that reads it on the Flipper.

use std::{convert::Infallible, fs, path::Path};

use oxiflipper_calls::LONGEST_CARD;
use oxiflipper_client::Error;
use oxiflipper_kit::Group;
use oxiflipper_modules::Bytes;
use oxiflipper_sandbox::{Checked, Refusal};

use crate::ask::here;

/// An app whose file is whole.
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The folder of `/ext/apps` that it goes to.
    pub group: &'static str,
    /// In bytes, while it is open.
    pub memory: usize,
    pub content: Vec<u8>,
}

struct Rest<'a>(&'a [u8]);

impl Bytes for Rest<'_> {
    type Error = Infallible;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Infallible> {
        let (now, rest) = self.0.split_at(into.len().min(self.0.len()));
        into[..now.len()].copy_from_slice(now);
        self.0 = rest;
        Ok(now.len())
    }
}

impl Package {
    pub fn read(content: Vec<u8>) -> Result<Self, Refusal<Infallible>> {
        let mut room = [0; LONGEST_CARD];
        let checked = oxiflipper_pretend::run(Checked::new(&mut Rest(&content), &mut room))?;
        let (card, memory) = (checked.package().card, checked.package().memory().size());
        Ok(Self {
            id: card.id.into(),
            name: card.name.english.into(),
            version: card.version.into(),
            group: folder(card.group),
            memory,
            content,
        })
    }

    pub fn open(path: &Path) -> Result<Self, Error> {
        let content = fs::read(path).map_err(|why| Error::Here { path: path.into(), why })?;
        Self::read(content).map_err(|refusal| here(path, why(refusal)))
    }
}

fn why(refusal: Refusal<Infallible>) -> &'static str {
    match refusal {
        Refusal::NotAnApp => "it is not an app. The file of one ends with .oxi, and `oxi app build` makes it",
        Refusal::OtherFirmware => {
            "it is an app for another firmware, and Oxiflipper cannot open those. Look for the same one as an .oxi file"
        }
        Refusal::TooNew => "it was made for a newer Oxiflipper than this oxi knows. Get a newer oxi",
        Refusal::TooOld => "it was made for an Oxiflipper of long ago. Build it again, or get a newer one",
        Refusal::Cut | Refusal::Changed | Refusal::NotAllowed => "it is not whole. Copy it again from where it came",
        Refusal::NoRoom => "it asks for more memory than there is. Give it less stack, or less that it keeps",
        Refusal::Unread(never) => match never {},
    }
}

/// As Momentum calls them, so that an app of the same kind is in the same place.
const fn folder(group: Group) -> &'static str {
    match group {
        Group::Bluetooth => "Bluetooth",
        Group::Games => "Games",
        Group::Gpio => "GPIO",
        Group::IButton => "iButton",
        Group::Infrared => "Infrared",
        Group::Media => "Media",
        Group::Nfc => "NFC",
        Group::Rfid => "RFID",
        Group::SubGhz => "Sub-GHz",
        Group::Tools => "Tools",
        Group::Usb => "USB",
    }
}
