// SPDX-License-Identifier: GPL-3.0-only

//! A result as the text of a tag, for a phone that is held to the device.

use oxiflipper_kit::Language;
use oxiflipper_ndef::{AHEAD, Writer, wrap};

/// What an NTAG216 has for a message, which is the largest tag that the device can be.
const AREA: usize = 872;
/// What an NTAG215 says that it has for one. Its memory goes on for eight bytes more, where a phone does not look.
const MIDDLE: usize = 496;
const MIDDLE_MEMORY: usize = 504;
/// What there is besides the text: the marks before and after the message, the start of its record, and the language.
const AROUND: usize = 5 + 7 + 3;

/// The longest text, in bytes.
pub const ROOM: usize = AREA - AROUND;

/// Puts it in the memory of the tag, from its first free page on, and says how much of it that is. None is a text that is
/// longer than [`ROOM`].
pub fn write(text: &str, language: Language, memory: &mut [u8]) -> Option<usize> {
    let mut writer = Writer::new(&mut memory[AHEAD..AREA]);
    let language = match language {
        Language::English => "en",
        Language::Portuguese => "pt",
    };
    writer.text(language, text);
    let message = writer.finish()?;
    let length = wrap(&mut memory[..AREA], message)?;
    // The device is the smallest tag with this much memory, and the end has to be where that tag has a message.
    Some(if (MIDDLE + 1..=MIDDLE_MEMORY).contains(&length) { MIDDLE_MEMORY + 1 } else { length })
}
