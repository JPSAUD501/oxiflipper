// SPDX-License-Identifier: GPL-3.0-only

use crate::{Crc, Flash, PAGE, Page};

/// A program of ours, by the mark that it ends with.
///
/// Another firmware has a part that runs from RAM too, and that one writes the radio stack and the option bytes. So the
/// resident part starts a program only when it has this mark, whatever the package says about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Program {
    /// It is at the start of the flash and stays there.
    Resident,
    /// It runs from RAM, and writes the flash.
    Updater,
}

impl Program {
    /// What it takes at the end of the program.
    pub const MARK: usize = 16;
    /// How much of the flash the resident part has, with its mark.
    pub const RESIDENT: usize = Page::RESIDENT as usize * PAGE;

    const NAME: &[u8; 4] = b"OXIF";

    /// The mark for a program that has all of this before it.
    pub fn mark(self, body: &[u8]) -> [u8; Self::MARK] {
        let mut sum = Crc::new();
        sum.add(body);
        self.mark_of(sum, body.len())
    }

    fn mark_of(self, mut sum: Crc, length: usize) -> [u8; Self::MARK] {
        let mut mark = [0; Self::MARK];
        mark[..4].copy_from_slice(Self::NAME);
        mark[4] = self.number();
        mark[8..12].copy_from_slice(&(length as u32).to_le_bytes());
        sum.add(&mark[..12]);
        mark[12..].copy_from_slice(&sum.sum().to_le_bytes());
        mark
    }

    /// Whether this is one, whole, from its first byte to the last of its mark.
    pub fn is(self, bytes: &[u8]) -> bool {
        bytes.split_last_chunk().is_some_and(|(body, mark)| *mark == self.mark(body))
    }

    /// Whether the resident part is at the start of the flash.
    pub fn is_resident_there(flash: &mut impl Flash) -> bool {
        let mut marked = Marked::default();
        let mut bytes = [0; 256];
        for page in Page::span(0..Page::RESIDENT) {
            for from in (0..PAGE).step_by(bytes.len()) {
                if flash.read(page, from, &mut bytes).is_err() {
                    return false;
                }
                marked.add(&bytes);
            }
        }
        marked.is(Self::Resident)
    }

    const fn number(self) -> u8 {
        match self {
            Self::Resident => 1,
            Self::Updater => 2,
        }
    }
}

/// Looks for the mark of a program that comes in pieces, each at least as long as the mark.
#[derive(Default)]
pub struct Marked {
    sum: Crc,
    length: usize,
    /// The last bytes that came. They are the mark, when nothing comes after them.
    end: [u8; Program::MARK],
}

impl Marked {
    pub fn add(&mut self, piece: &[u8]) {
        if self.length > 0 {
            self.sum.add(&self.end);
        }
        let Some((body, end)) = piece.split_last_chunk() else { return };
        self.sum.add(body);
        self.end = *end;
        self.length += piece.len();
    }

    /// Whether what came is this program, whole.
    pub fn is(&self, program: Program) -> bool {
        self.length > 0 && self.end == program.mark_of(self.sum, self.length - Program::MARK)
    }
}
