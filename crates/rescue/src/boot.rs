// SPDX-License-Identifier: GPL-3.0-only

use crate::State;

/// What a firmware asks of the next start, in the place and with the numbers that upstream has for it (**Read** in
/// `targets/f7/furi_hal/furi_hal_rtc.c` and `.h`). So each firmware can start what the other one left waiting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Normal,
    /// ST's bootloader, for a computer.
    Rom,
    Update,
    /// Upstream brings back the settings and puts in its files after an update of its flash. We have no use for it.
    AfterUpdate,
    /// Our recovery, as when Left is held. The number is ours: upstream only goes to 4.
    Recovery,
}

impl Mode {
    /// Which words beside the clock have it: how upstream knows its own words, and some settings of its system.
    pub const WORDS: [usize; 2] = [0, 1];

    const MARK: u32 = 0x10f1;
    const PLACE: u32 = 16;

    pub const fn read([mark, system]: [u32; 2]) -> Self {
        match system >> Self::PLACE & 0xf {
            _ if mark != Self::MARK => Self::Normal,
            1 => Self::Rom,
            3 => Self::Update,
            4 => Self::AfterUpdate,
            8 => Self::Recovery,
            _ => Self::Normal,
        }
    }

    /// The words with this in them. The settings that upstream keeps there stay.
    pub const fn over(self, [mark, system]: [u32; 2]) -> [u32; 2] {
        let number = match self {
            Self::Normal => 0,
            Self::Rom => 1,
            Self::Update => 3,
            Self::AfterUpdate => 4,
            Self::Recovery => 8,
        };
        let system = if mark == Self::MARK { system & !(0xf << Self::PLACE) } else { 0 };
        [Self::MARK, system | number << Self::PLACE]
    }
}

/// What a firmware on trial and the resident part tell each other over a restart, in one word that a loss of power can
/// take away. When it does, the trial begins again, and nobody is sent to the recovery for having no battery.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Notes {
    /// How many times the firmware was started since it is there.
    pub starts: u8,
    /// It says that it works.
    pub works: bool,
}

impl Notes {
    /// Which word beside the clock has it. Upstream uses the first eight of the twenty.
    pub const WORD: usize = 16;

    const MARK: u32 = 0x0f11_0000;

    pub const fn read(word: u32) -> Self {
        if word & 0xffff_0000 != Self::MARK {
            return Self { starts: 0, works: false };
        }
        Self { starts: word as u8, works: word & 0x100 != 0 }
    }

    pub const fn word(self) -> u32 {
        Self::MARK | (self.works as u32) << 8 | self.starts as u32
    }
}

/// What the resident part sees when the device starts.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub state: &'a State,
    /// The place of the firmware begins as a firmware does.
    pub has_firmware: bool,
    /// The person holds Left, or the firmware asked for the recovery before it restarted.
    pub wants_recovery: bool,
    /// The firmware asked for an update before it restarted.
    pub is_asked: bool,
    pub notes: Notes,
    /// There is no updater to start. It takes long to know, so at first nobody does.
    pub has_no_updater: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Firmware,
    /// The updater of the card. When there is none, this is asked again with that.
    Updater,
    /// Nothing, until the person says what.
    Recovery,
}

/// How many times a firmware that never says that it works is started.
const TRIES: u8 = 3;

pub fn start(seen: &Seen<'_>) -> Start {
    let is_whole = !matches!(seen.state, State::Writing(_)) && seen.has_firmware;
    let is_failing = matches!(seen.state, State::Trying(_)) && !seen.notes.works && seen.notes.starts >= TRIES;
    let is_unfinished = matches!(seen.state, State::Writing(_) | State::Files(_));
    match () {
        () if seen.wants_recovery => Start::Recovery,
        () if (is_unfinished || seen.is_asked) && !seen.has_no_updater => Start::Updater,
        () if is_whole && !is_failing => Start::Firmware,
        () => Start::Recovery,
    }
}
