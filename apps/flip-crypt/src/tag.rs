// SPDX-License-Identifier: GPL-3.0-only

//! A result as the text of a tag, for a phone that is held to the device.

use oxiflipper_kit::Language;
use oxiflipper_ndef::{Writer, wrapped};

/// What an NTAG216 has for a message, which is the largest tag that the device can be.
const AREA: usize = 872;
/// What an NTAG215 says that it has for one. Its memory goes on for eight bytes more, where a phone does not look.
const MIDDLE: usize = 496;
const MIDDLE_MEMORY: usize = 504;
/// What there is besides the text: the marks before and after the message, the start of its record, and the language.
const AROUND: usize = 5 + 7 + 3;

/// The longest text, in bytes.
pub const ROOM: usize = AREA - AROUND;

/// What is in the tag from its first free page on.
pub struct Memory {
    bytes: [u8; AREA],
    length: usize,
}

impl Memory {
    /// None is a text that is longer than [`ROOM`].
    pub fn new(text: &str, language: Language) -> Option<Self> {
        let mut message = [0; AREA];
        let mut writer = Writer::new(&mut message);
        let language = match language {
            Language::English => "en",
            Language::Portuguese => "pt",
        };
        writer.text(language, text);
        let length = writer.finish()?;
        let mut memory = Self { bytes: [0; AREA], length: 0 };
        for byte in wrapped(&message[..length]) {
            *memory.bytes.get_mut(memory.length)? = byte;
            memory.length += 1;
        }
        // The device is the smallest tag with this much memory, and the end has to be where that tag has a message.
        if (MIDDLE + 1..=MIDDLE_MEMORY).contains(&memory.length) {
            memory.length = MIDDLE_MEMORY + 1;
        }
        Some(memory)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
