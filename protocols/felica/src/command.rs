// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Frame, Told};

pub(crate) const POLL: u8 = 0x00;
pub(crate) const REQUEST_SERVICE: u8 = 0x02;
pub(crate) const REQUEST_RESPONSE: u8 = 0x04;
pub(crate) const READ: u8 = 0x06;
pub(crate) const WRITE: u8 = 0x08;
/// Gives the areas and services of a system, one at a time.
pub(crate) const SEARCH: u8 = 0x0A;
pub(crate) const REQUEST_SYSTEMS: u8 = 0x0C;

/// Either half of the code of a system, when any will do.
pub(crate) const ANY_SYSTEM: u8 = 0xFF;

/// The service through which the blocks of a Lite are written, and the one through which all of them are read.
pub(crate) const LITE_WRITE: u16 = 0x0009;
pub(crate) const LITE_READ: u16 = 0x000B;

/// What a card says when it did as it was told, and what it says when it also wants a reader to know that it wears out.
pub(crate) const DONE: [u8; 2] = [0, 0];
pub(crate) const DONE_AND_WORN: [u8; 2] = [0xFF, 0x71];

/// The first bit of an entry in the list of blocks: its number has one byte and not two.
const SHORT: u8 = 0x80;

/// Writes a command for one card, or its answer.
pub(crate) fn say(frame: &mut Frame, code: u8, idm: [u8; 8], parts: &[&[u8]]) {
    let length = parts.iter().map(|part| part.len()).sum::<usize>() + 10;
    frame.push(length as u8);
    frame.push(code);
    frame.extend(&idm);
    parts.iter().for_each(|part| frame.extend(part));
}

/// What comes after the command and the number of the card, in a frame that is as long as it says.
pub(crate) fn split(frame: &[u8]) -> Option<(u8, [u8; 8], &[u8])> {
    let (&[length, code], rest) = frame.split_first_chunk()?;
    let (idm, rest) = rest.split_first_chunk()?;
    (usize::from(length) == frame.len()).then_some((code, *idm, rest))
}

/// What a card answered to this command.
pub(crate) fn answered(told: Told<'_>, command: u8, idm: [u8; 8]) -> Option<&[u8]> {
    let Told::Checked(answer) = told else { return None };
    let (code, from, rest) = split(answer)?;
    (code == command + 1 && from == idm).then_some(rest)
}

/// What a card says about blocks that it was asked for: all of them, or the two bytes that say why not.
pub(crate) fn blocks(rest: &[u8]) -> Option<Result<&[[u8; 16]], [u8; 2]>> {
    match *rest {
        [0, _, count, ref data @ ..] => {
            let (blocks, more) = data.as_chunks();
            (blocks.len() == usize::from(count) && more.is_empty()).then_some(Ok(blocks))
        }
        [first, second, ..] if first != 0 => Some(Err([first, second])),
        _ => None,
    }
}

/// Asks for up to four blocks behind one service. Their numbers have one byte, and those are all that a file can hold.
pub(crate) fn read(frame: &mut Frame, idm: [u8; 8], service: u16, numbers: &[u8]) {
    let [low, high] = service.to_le_bytes();
    let mut list = [0; 8];
    let list = elements(numbers, &mut list);
    say(frame, READ, idm, &[&[1, low, high, numbers.len() as u8], list]);
}

/// Writes blocks of a Lite, which takes one, and its proof as a second one.
pub(crate) fn write<const COUNT: usize>(frame: &mut Frame, idm: [u8; 8], blocks: [(u8, [u8; 16]); COUNT]) {
    let [low, high] = LITE_WRITE.to_le_bytes();
    let mut list = [0; 8];
    let list = elements(&blocks.map(|(number, _)| number), &mut list);
    say(frame, WRITE, idm, &[&[1, low, high, COUNT as u8], list, blocks.map(|(_, data)| data).as_flattened()]);
}

fn elements<'a>(numbers: &[u8], list: &'a mut [u8; 8]) -> &'a [u8] {
    let (elements, _) = list.as_chunks_mut();
    elements.iter_mut().zip(numbers).for_each(|(element, number)| *element = [SHORT, *number]);
    &list[..numbers.len().min(4) * 2]
}

/// A block that a reader wants.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Wanted {
    /// Which of the services in the question, and how it is used. Only 0 is of use to us.
    pub service: u8,
    pub mode: u8,
    pub number: u16,
}

/// Takes the first block out of a list.
pub(crate) fn wanted(list: &mut &[u8]) -> Option<Wanted> {
    let (first, number) = match **list {
        [first, number, ref rest @ ..] if first & SHORT != 0 => {
            *list = rest;
            (first, number.into())
        }
        [first, low, high, ref rest @ ..] if first & SHORT == 0 => {
            *list = rest;
            (first, u16::from_le_bytes([low, high]))
        }
        _ => return None,
    };
    Some(Wanted { service: first & 0x0F, mode: first >> 4 & 7, number })
}
