// SPDX-License-Identifier: GPL-3.0-only

//! How a reader picks one key out of all that are on its wire. Each chip on 1-Wire does this the same way, and what it
//! says after that is its own.

use oxiflipper_edges::Hold;

use crate::Rom;

#[derive(Clone, Copy, Debug)]
pub struct Picking {
    rom: Rom,
    does: Does,
    is_fast: bool,
    stage: Stage,
}

/// What not every chip knows.
#[derive(Clone, Copy, Debug)]
pub struct Does {
    /// It also says its number to 0x0F, as the oldest keys do.
    pub answers_old_read: bool,
    pub knows_overdrive: bool,
}

/// What it means that the wire rose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rose {
    /// Nobody pulled it to talk. What was going on is over.
    Dead,
    /// Another chip says that it is there for longer than any may. What was going on is over.
    Crowded,
    /// The reader starts again, and the chip says that it is there.
    Reset(Hold),
    /// The reader is still busy with picking.
    Picking,
    /// From now on the reader talks to this chip.
    Picked {
        /// The reader knows the whole number.
        is_identified: bool,
    },
    /// The reader wrote this bit to the chip that it picked, or read one, which looks like a one.
    Bit(bool),
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    /// Quiet until the next reset.
    Idle,
    /// The chip says that it is there.
    Presence {
        /// Somebody pulled the wire before the chip did: another one that is faster, or a reader whose contact is loose.
        was_missed: bool,
    },
    /// The bits that came so far, from the top.
    Command {
        value: u8,
        count: u8,
    },
    /// Each bit of the number that the reader wants is compared with that of this chip.
    Match {
        at: u8,
    },
    Search {
        at: u8,
        turn: Turn,
    },
    SayRom {
        at: u8,
    },
    Picked,
}

#[derive(Clone, Copy, Debug)]
enum Turn {
    Bit,
    Opposite,
    Choice,
}

/// How long a one may be at most. A reader pulls the wire for 1 to 15 us, and for 1 to 2 us at overdrive speed.
const LONGEST_ONE: u32 = 20;
const LONGEST_FAST_ONE: u32 = 2;
/// From these on it is a reset.
const RESET: u32 = 136;
const FAST_RESET: u32 = 48;
/// A reset that is longer than this also ends the overdrive.
const LONGEST_FAST_RESET: u32 = 80;
/// Beyond this the wire was not pulled by a reader. It is one without power, or held by something.
const LONGEST_RESET: u32 = 1200;
/// A chip says that it is there 15 to 60 us after a reset, for 60 to 240 us. So all of them are done after this.
const PRESENCE: u32 = 300;
/// When this chip pulls the wire and it is low for longer than this, another one holds it. It is upstream's limit.
const LONGEST_PRESENCE: u32 = 480;
const LONGEST_FAST_PRESENCE: u32 = 24;

impl Picking {
    pub const fn new(rom: Rom, does: Does) -> Self {
        Self { rom, does, is_fast: false, stage: Stage::Idle }
    }

    pub const fn is_fast(&self) -> bool {
        self.is_fast
    }

    /// How long the wire is held when it falls. Once the chip was picked, `own` is the bit that it says.
    pub fn answer(&self, own: impl FnOnce() -> bool) -> Option<u32> {
        let bit = match self.stage {
            Stage::SayRom { at } | Stage::Search { at, turn: Turn::Bit } => self.rom.bit(at),
            Stage::Search { at, turn: Turn::Opposite } => !self.rom.bit(at),
            Stage::Picked => own(),
            _ => true,
        };
        (!bit).then_some(if self.is_fast { 3 } else { 30 })
    }

    /// See [`Key::missed`](oxiflipper_edges::Key::missed).
    pub const fn missed(&mut self) {
        if let Stage::Presence { was_missed } = &mut self.stage {
            *was_missed = true;
        }
    }

    /// Whether the chip says its number now.
    pub const fn says_number(&self) -> bool {
        matches!(self.stage, Stage::SayRom { .. })
    }

    /// Whether that is a zero. At overdrive speed the time of a short pull is not known well enough to be sure.
    pub const fn is_surely_zero(&self, low: u32) -> bool {
        !self.is_fast && LONGEST_ONE < low && low < RESET
    }

    pub fn rose(&mut self, low: u32) -> Rose {
        if low > LONGEST_RESET {
            self.is_fast = false;
            self.stage = Stage::Idle;
            return Rose::Dead;
        }
        match self.stage {
            // It pulled the wire itself, so this is no reset, however long another one made it.
            Stage::Presence { was_missed: false } => {
                if low > if self.is_fast { LONGEST_FAST_PRESENCE } else { LONGEST_PRESENCE } {
                    self.stage = Stage::Idle;
                    return Rose::Crowded;
                }
                self.stage = Stage::Command { value: 0, count: 0 };
                return Rose::Picking;
            }
            Stage::Presence { was_missed: true } if low < if self.is_fast { FAST_RESET } else { PRESENCE } => {
                self.stage = Stage::Command { value: 0, count: 0 };
                return Rose::Picking;
            }
            _ => {}
        }
        if low >= if self.is_fast { FAST_RESET } else { RESET } {
            self.is_fast &= low <= LONGEST_FAST_RESET;
            self.stage = Stage::Presence { was_missed: false };
            // Upstream does not wait at overdrive speed, but takes about as long to get there as the datasheet asks for.
            return Rose::Reset(if self.is_fast { Hold { after: 2, low: 10 } } else { Hold { after: 20, low: 100 } });
        }
        let bit = low <= if self.is_fast { LONGEST_FAST_ONE } else { LONGEST_ONE };
        self.took(bit)
    }

    fn took(&mut self, bit: bool) -> Rose {
        const LAST: u8 = Rom::BITS - 1;

        self.stage = match self.stage {
            // A reset, or the end of one, was looked at before.
            Stage::Idle | Stage::Presence { .. } => Stage::Idle,
            Stage::Command { value, count } => {
                let value = value >> 1 | u8::from(bit) << 7;
                if count == 7 {
                    return self.command(value);
                }
                Stage::Command { value, count: count + 1 }
            }
            Stage::Match { at } if bit == self.rom.bit(at) => {
                if at == LAST {
                    return self.picked(true);
                }
                Stage::Match { at: at + 1 }
            }
            // The other ones of its kind have to go on at regular speed until the next reset.
            Stage::Match { .. } => {
                self.is_fast = false;
                Stage::Idle
            }
            Stage::Search { at, turn: Turn::Bit } => Stage::Search { at, turn: Turn::Opposite },
            Stage::Search { at, turn: Turn::Opposite } => Stage::Search { at, turn: Turn::Choice },
            Stage::Search { at, turn: Turn::Choice } if bit != self.rom.bit(at) => Stage::Idle,
            Stage::Search { at: LAST, .. } | Stage::SayRom { at: LAST } => return self.picked(true),
            Stage::Search { at, .. } => Stage::Search { at: at + 1, turn: Turn::Bit },
            Stage::SayRom { at } => Stage::SayRom { at: at + 1 },
            Stage::Picked => return Rose::Bit(bit),
        };
        Rose::Picking
    }

    const fn command(&mut self, command: u8) -> Rose {
        self.stage = match command {
            0x33 => Stage::SayRom { at: 0 },
            0x0F if self.does.answers_old_read => Stage::SayRom { at: 0 },
            0x55 => Stage::Match { at: 0 },
            0xF0 => Stage::Search { at: 0, turn: Turn::Bit },
            0xCC => return self.picked(false),
            0x3C if self.does.knows_overdrive => {
                self.is_fast = true;
                return self.picked(false);
            }
            0x69 if self.does.knows_overdrive => {
                self.is_fast = true;
                Stage::Match { at: 0 }
            }
            _ => Stage::Idle,
        };
        Rose::Picking
    }

    const fn picked(&mut self, is_identified: bool) -> Rose {
        self.stage = Stage::Picked;
        Rose::Picked { is_identified }
    }
}
