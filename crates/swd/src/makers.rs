// SPDX-License-Identifier: GPL-3.0-only

//! The names of those who make chips, by the number that JEDEC gave them (JEP106BF.01, October 2022), as OpenOCD has
//! them.
//!
//! The table is a text of 42 KB, `makers.txt`: in each line the number, three digits of hex, and the name, sorted by the
//! number. It is a table for the card. An app puts the file there, or has it there from the firmware, and feeds a
//! [`Search`] with what it reads. [`MAKERS`] is the same text for whoever has the room, and what does not use it does not
//! get it into its code.

use core::ops::ControlFlow;

use crate::registers::Designer;

pub static MAKERS: &str = include_str!("makers.txt");

/// The longest name takes 66 bytes.
const LONGEST: usize = 72;

/// The name in [`MAKERS`].
pub fn maker(designer: Designer) -> Option<&'static str> {
    MAKERS.lines().find(|line| number(line.as_bytes()) == Some(designer.0))?.get(4..)
}

/// Looks for one name in the text, which comes in pieces of any size.
#[derive(Clone, Debug)]
pub struct Search {
    designer: Designer,
    line: [u8; LONGEST],
    length: usize,
}

fn number(line: &[u8]) -> Option<u16> {
    u16::from_str_radix(core::str::from_utf8(line.get(..3)?).ok()?, 16).ok()
}

impl Search {
    pub const fn new(designer: Designer) -> Self {
        Self { designer, line: [0; LONGEST], length: 0 }
    }

    /// Takes the next piece. It says when there is no more to read, because the name was found or cannot come any more.
    /// At the end of the text [`Search::name`] is right as well.
    pub fn feed(&mut self, piece: &[u8]) -> ControlFlow<()> {
        for &byte in piece {
            if byte == b'\n' {
                match number(&self.line[..self.length]) {
                    Some(number) if number >= self.designer.0 => return ControlFlow::Break(()),
                    _ => self.length = 0,
                }
            } else if let Some(place) = self.line.get_mut(self.length) {
                *place = byte;
                self.length += 1;
            }
        }
        ControlFlow::Continue(())
    }

    pub fn name(&self) -> Option<&str> {
        let line = &self.line[..self.length];
        let name = line.get(4..).filter(|_| number(line) == Some(self.designer.0))?;
        core::str::from_utf8(name).ok()
    }
}
