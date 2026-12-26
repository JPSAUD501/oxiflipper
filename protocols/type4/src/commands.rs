// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Trouble;
use oxiflipper_nfc::apdu::{Command, Status, answer};
use oxiflipper_nfc::blocks::Message;

/// The application for phones, from the NFC Forum's Type 4 Tag specification.
pub const APPLICATION: [u8; 7] = [0xD2, 0x76, 0x00, 0x00, 0x85, 0x01, 0x01];
/// The files of a card are all inside of this one, whose name is nearly the same.
pub const CARD: [u8; 7] = [0xD2, 0x76, 0x00, 0x00, 0x85, 0x01, 0x00];
pub const CONTAINER_FILE: u16 = 0xE103;

/// The most that goes in one message, in both directions. Momentum's number: it fits in a frame of 256 bytes.
pub const MOST_AT_ONCE: u16 = 246;
/// Where the last read or write can start.
pub const LAST_START: u16 = 0x7FFF;

pub const SELECT: u8 = 0xA4;
pub const READ: u8 = 0xB0;
pub const UPDATE: u8 = 0xD6;

/// What NXP's own commands answer inside of these: 91 and the status that they had before.
pub const NATIVE_DONE: Status = Status(0x9100);
pub const NATIVE_MORE: Status = Status(0x91AF);

pub fn select_file(file: u16, message: &mut Message) {
    let data = &file.to_be_bytes();
    Command { class: 0, instruction: SELECT, parameters: [0, 0x0C], data, expects: None }.write(message);
}

pub fn read(start: u16, most: u16, message: &mut Message) {
    let (parameters, expects) = (start.to_be_bytes(), Some(most.into()));
    Command { class: 0, instruction: READ, parameters, data: &[], expects }.write(message);
}

pub fn update(start: u16, data: &[u8], message: &mut Message) {
    Command { class: 0, instruction: UPDATE, parameters: start.to_be_bytes(), data, expects: None }.write(message);
}

pub fn native(instruction: u8, data: &[u8], message: &mut Message) {
    Command { class: 0x90, instruction, parameters: [0, 0], data, expects: Some(256) }.write(message);
}

/// What came back from a card that answers in the right form.
pub fn answered(told: Result<&[u8], Trouble>) -> Result<(&[u8], Status), Trouble> {
    answer(told?).ok_or(Trouble::Unexpected)
}
