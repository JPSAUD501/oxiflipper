// SPDX-License-Identifier: GPL-3.0-only

/// Follows what is asked of a key, slot by slot, to know whether it changes something of it. Somebody can then ask the
/// person before it goes out.
///
/// A key takes what comes after a reset as a command that says whom it is about, and the next one says what to do. What is
/// not known to only look counts as a change, as with each command that a blank takes and no real key has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Changes {
    stage: Stage,
    /// The bits of the command so far, the lowest one first.
    bits: u8,
    count: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Whom,
    /// A number goes by, in so many more slots.
    Number(u8),
    What,
    Looks,
    Changes,
}

impl Changes {
    pub const NEW: Self = Self { stage: Stage::Whom, bits: 0, count: 0 };
    /// It is not known what went out.
    pub const UNKNOWN: Self = Self { stage: Stage::Changes, bits: 0, count: 0 };

    /// Whether anything since the reset changes the key. All that comes before the next reset does too.
    pub const fn are_there(&self) -> bool {
        matches!(self.stage, Stage::Changes)
    }

    /// What is written. To read a byte is to write 0xFF.
    pub fn byte(&mut self, byte: u8) {
        (0..8).for_each(|at| self.bit(byte >> at & 1 == 1));
    }

    pub const fn bit(&mut self, bit: bool) {
        match self.stage {
            Stage::Looks | Stage::Changes => return,
            Stage::Number(left) => {
                self.stage = if left > 1 { Stage::Number(left - 1) } else { Stage::What };
                return;
            }
            Stage::Whom | Stage::What => {}
        }
        self.bits |= (bit as u8) << self.count;
        self.count += 1;
        if self.count < 8 {
            return;
        }
        let command = core::mem::replace(&mut self.bits, 0);
        self.count = 0;
        self.stage = match (self.stage, command) {
            // To read its number, or to choose it by that, at both speeds.
            (Stage::Whom, 0x33 | 0x0F | 0x55 | 0x69) => Stage::Number(64),
            // A search has three slots for each bit: two that read, and one that chooses.
            (Stage::Whom, 0xF0 | 0xEC) => Stage::Number(192),
            // Whichever is there.
            (Stage::Whom, 0xCC | 0x3C | 0xA5) => Stage::What,
            // To read the memory, what it holds before it is copied, its status, and the register of a DS1971.
            (Stage::What, 0xF0 | 0xAA | 0xBE | 0x66 | 0xC3) => Stage::Looks,
            _ => Stage::Changes,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::Changes;

    fn changes(bytes: &[u8]) -> bool {
        let mut changes = Changes::NEW;
        bytes.iter().for_each(|byte| changes.byte(*byte));
        changes.are_there()
    }

    #[test]
    fn what_writes_is_told_from_what_looks() {
        let number = [0x08, 1, 2, 3, 4, 5, 6, 7];
        let chosen = |what: &[u8]| changes(&[&[0x55], &number[..], what].concat());
        assert!(!changes(&[&[0x33], &[0xFF; 8][..], &[0xF0, 0, 0]].concat()), "its number and its memory are read");
        assert!(!chosen(&[0xF0, 0x0F, 0x55]) && !chosen(&[0xAA, 0xFF]));
        assert!(chosen(&[0x0F, 0, 0, 1]) && chosen(&[0x55, 0, 0, 7]) && changes(&[0xCC, 0x0F]));
        // The blanks of an RW1990 and a TM2004.
        assert!(changes(&[0xD1]) && changes(&[0xD5]) && changes(&[&[0x33], &[0xFF; 8][..], &[0x3C]].concat()));
    }

    /// Bit by bit it is the same, also right after a search.
    #[test]
    fn a_command_cannot_hide_after_a_search() {
        let mut changes = Changes::NEW;
        changes.byte(0xF0);
        (0..192).for_each(|_| changes.bit(false));
        assert!(!changes.are_there());
        let mut looks = changes;
        looks.byte(0xF0);
        assert!(!looks.are_there());
        changes.byte(0x55);
        assert!(changes.are_there());
    }
}
