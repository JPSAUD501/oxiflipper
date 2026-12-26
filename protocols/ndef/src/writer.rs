// SPDX-License-Identifier: GPL-3.0-only

use crate::meaning::{ANDROID_APP, BLUETOOTH, LOW_ENERGY, PREFIXES, VCARD, WIFI};
use crate::{Format, Security};

const FIRST: u8 = 0x80;
const LAST: u8 = 0x40;
const SHORT: u8 = 0x10;

/// Puts a message together in memory that somebody lends to it, a record after the other.
///
/// ```
/// let mut memory = [0; 64];
/// let mut message = oxiflipper_ndef::Writer::new(&mut memory);
/// message.poster("https://example.org", "en", "An example");
/// assert_eq!(message.finish(), Some(38));
/// ```
#[derive(Debug)]
pub struct Writer<'a> {
    memory: &'a mut [u8],
    length: usize,
    /// Where the last record starts.
    last: Option<usize>,
    is_cut: bool,
}

impl<'a> Writer<'a> {
    pub fn new(memory: &'a mut [u8]) -> Self {
        Self { memory, length: 0, last: None, is_cut: false }
    }

    /// How long the message is. None is when there was no room for all of it. One without a record has an empty one.
    pub fn finish(mut self) -> Option<usize> {
        if self.last.is_none() {
            self.put(&[FIRST | LAST | SHORT, 0, 0]);
        }
        (!self.is_cut).then_some(self.length)
    }

    fn put(&mut self, bytes: &[u8]) {
        match self.memory.get_mut(self.length..self.length + bytes.len()) {
            Some(room) if !self.is_cut => {
                room.copy_from_slice(bytes);
                self.length += bytes.len();
            }
            _ => self.is_cut = true,
        }
    }

    /// Any record, with a payload in parts. A kind has 255 bytes at most.
    pub fn record(&mut self, format: Format, kind: &[u8], payload: &[&[u8]]) {
        self.write(format, kind, |message| payload.iter().for_each(|part| message.put(part)));
    }

    fn write(&mut self, format: Format, kind: &[u8], payload: impl FnOnce(&mut Self)) {
        let format = match format {
            Format::Empty => 0,
            Format::WellKnown => 1,
            Format::Media => 2,
            Format::Link => 3,
            Format::External => 4,
            Format::Unknown | Format::Wrong => 5,
        };
        let Ok(kind_length) = u8::try_from(kind.len()) else {
            self.is_cut = true;
            return;
        };
        let start = self.length;
        let first = if self.last.is_none() { FIRST } else { 0 };
        self.put(&[first | LAST | SHORT | format, kind_length, 0]);
        self.put(kind);
        let payload_start = self.length;
        payload(self);
        if self.is_cut {
            return;
        }

        let length = self.length - payload_start;
        match u8::try_from(length) {
            Ok(length) => self.memory[start + 2] = length,
            Err(_) => {
                // A long one has three more bytes for its length.
                let end = self.length;
                self.put(&[0; 3]);
                if self.is_cut {
                    return;
                }
                self.memory.copy_within(start + 3..end, start + 6);
                self.memory[start] &= !SHORT;
                self.memory[start + 2..start + 6].copy_from_slice(&(length as u32).to_be_bytes());
            }
        }
        if let Some(last) = self.last.replace(start) {
            self.memory[last] &= !LAST;
        }
    }

    /// A link. The start that most of them have takes one byte.
    pub fn link(&mut self, link: &str) {
        let (number, prefix) = (0..)
            .zip(PREFIXES)
            .filter(|(_, prefix)| link.starts_with(prefix))
            .fold((0, ""), |longest, next| if next.1.len() > longest.1.len() { next } else { longest });
        self.record(Format::WellKnown, b"U", &[&[number], &link.as_bytes()[prefix.len()..]]);
    }

    /// The language is as in `en` or `pt-BR`.
    pub fn text(&mut self, language: &str, text: &str) {
        let language = &language.as_bytes()[..language.len().min(0x3F)];
        self.record(Format::WellKnown, b"T", &[&[language.len() as u8], language, text.as_bytes()]);
    }

    /// A link with a title.
    pub fn poster(&mut self, link: &str, language: &str, title: &str) {
        self.write(Format::WellKnown, b"Sp", |message| {
            let outside = message.last.take();
            message.link(link);
            message.text(language, title);
            message.last = outside;
        });
    }

    /// A whole vCard.
    pub fn contact(&mut self, card: &str) {
        self.record(Format::Media, VCARD.as_bytes(), &[card.as_bytes()]);
    }

    /// An open network has an empty key.
    pub fn wifi(&mut self, name: &str, key: &str, security: Security) {
        self.write(Format::Media, WIFI.as_bytes(), |message| {
            let is_open = security == Security::Open;
            // AES, as nearly all networks have, and both for those that go back to WPA.
            let encryption = match security {
                Security::Open => 1,
                Security::Wpa | Security::WpaOrWpa2 => 0x0C,
                _ => 8_u16,
            };
            let key = if is_open { "" } else { key };
            let length = 5 + 4 + name.len() + 6 + 6 + 4 + key.len() + 10;
            let mut put = |kind: u16, value: &[u8]| {
                message.put(&kind.to_be_bytes());
                message.put(&(value.len() as u16).to_be_bytes());
                message.put(value);
            };
            put(0x100E, &[]);
            put(0x1026, &[1]);
            put(0x1045, name.as_bytes());
            put(0x1003, &u16::from(security).to_be_bytes());
            put(0x100F, &encryption.to_be_bytes());
            put(0x1027, key.as_bytes());
            // It is for any device.
            put(0x1020, &[0xFF; 6]);
            message.fix_length(length);
        });
    }

    /// Puts the length of everything after it into the four bytes that are this far from the end.
    fn fix_length(&mut self, length: usize) {
        if !self.is_cut {
            let start = self.length - length - 2;
            self.memory[start..start + 2].copy_from_slice(&(length as u16).to_be_bytes());
        }
    }

    /// A device to pair with. The address is as people write it.
    pub fn bluetooth(&mut self, address: [u8; 6], name: &str, is_low_energy: bool) {
        let mut address = address;
        address.reverse();
        let name = &name.as_bytes()[..name.len().min(0xF0)];
        let name_length = name.len() as u8 + 1;
        if is_low_energy {
            // An address that never changes, of a device that others look for.
            let start =
                [8, 0x1B, address[0], address[1], address[2], address[3], address[4], address[5], 0, 2, 0x1C, 0];
            self.record(Format::Media, LOW_ENERGY.as_bytes(), &[&start, &[name_length, 0x09], name]);
        } else {
            let length = 8 + 2 + name.len() as u16;
            let parts: [&[u8]; 4] = [&length.to_le_bytes(), &address, &[name_length, 0x09], name];
            self.record(Format::Media, BLUETOOTH.as_bytes(), &parts);
        }
    }

    pub fn android_app(&mut self, name: &str) {
        self.record(Format::External, ANDROID_APP.as_bytes(), &[name.as_bytes()]);
    }
}
