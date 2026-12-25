// SPDX-License-Identifier: GPL-3.0-only

//! What the smart card of the test answers. Its commands are those of the test app of Momentum, so the same script tests
//! both.

/// The shortest one that is right: a card that says nothing about itself.
pub const ANSWER_TO_RESET: &[u8] = &[0x3B, 0x00];

/// Room for all that a short command can ask for, and how it went.
pub const ANSWER: usize = 258;
/// The longest command: its class, instruction and two parameters, 255 bytes with their length, and what it asks for.
pub const COMMAND: usize = 261;

/// How it went, as the two bytes at the end of each answer.
type Status = [u8; 2];

const DONE: Status = [0x90, 0x00];
const WRONG_LENGTH: Status = [0x67, 0x00];
const WRONG_PARAMETERS: Status = [0x6A, 0x00];
const WRONG_EXPECTED: Status = [0x6C, 0x00];
const NO_INSTRUCTION: Status = [0x6D, 0x00];
const NO_CLASS: Status = [0x6E, 0x00];
const CANNOT_FINISH: Status = [0x6F, 0x00];

/// `length` is that of the whole command, of which `command` may only have the start. It gives how long the answer is.
pub fn answer(command: &[u8], length: usize, into: &mut [u8; ANSWER]) -> usize {
    let (data, status) = if length > command.len() { (&[][..], CANNOT_FINISH) } else { decide(command) };
    into[..data.len()].copy_from_slice(data);
    into[data.len()..data.len() + 2].copy_from_slice(&status);
    data.len() + 2
}

fn decide(command: &[u8]) -> (&[u8], Status) {
    let only = |status| (&[][..], status);
    let [class, instruction, one, two, rest @ ..] = command else { return only(WRONG_LENGTH) };
    if *class != 1 {
        return only(NO_CLASS);
    }
    // How many bytes it wants. 0 is for as many as there can be.
    let wants = |byte: u8| if byte == 0 { 256 } else { usize::from(byte) };
    let (data, wanted) = match rest {
        [] => (&[][..], 0),
        [wanted] => (&[][..], wants(*wanted)),
        [length, rest @ ..] => match rest.split_at_checked(usize::from(*length)) {
            Some((data, [])) if !data.is_empty() => (data, 0),
            Some((data, [wanted])) if !data.is_empty() => (data, wants(*wanted)),
            _ => return only(WRONG_LENGTH),
        },
    };
    let is_plain = *one == 0 && *two == 0;
    match instruction {
        1 => only(if data.is_empty() { DONE } else { WRONG_LENGTH }),
        2..=4 if !is_plain => only(WRONG_PARAMETERS),
        2 if !data.is_empty() => only(WRONG_LENGTH),
        2 if wanted < 2 => only(WRONG_EXPECTED),
        2 => (&[0x62, 0x63], DONE),
        3 => only(if data.len() == 2 { DONE } else { WRONG_LENGTH }),
        4 if data.is_empty() => only(WRONG_LENGTH),
        4 if wanted < data.len() => only(WRONG_EXPECTED),
        4 => (data, DONE),
        _ => only(NO_INSTRUCTION),
    }
}
