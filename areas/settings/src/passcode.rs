// SPDX-License-Identifier: GPL-3.0-only

//! The passcode, as it is chosen, given twice, and given once more to change it.

use oxiflipper_design::{Key, Touch, Turn, system::Passcode};
use oxiflipper_ui::{Both, Code, Settings as Device, Shown, Sight, options::NoOptions};

use crate::say::short;

const CURRENT: Both = Both("Current passcode", "Código atual");
const NEW: Both = Both("New passcode", "Novo código");
const AGAIN: Both = Both("Once more", "Mais uma vez");
const ARROWS_AND_OK: Both = Both("Arrows and OK", "Setas e OK");
const WRONG: Both = Both("Wrong. Try again", "Errado. Tente de novo");
/// Followed by how many seconds it is.
const WRONG_WAIT: Both = Both("Wrong. Wait", "Errado. Espere");
const DIFFERENT: Both = Both("Different. Start again", "Diferente. Comece de novo");

/// One time that the steps are given.
pub(crate) struct Asking {
    stage: Stage,
    steps: [Key; Code::LONGEST],
    given: usize,
    /// What was wrong with those from before.
    wrong: Option<Both>,
    /// For how long none are taken, in milliseconds.
    wait: u32,
}

#[derive(Clone, Copy)]
enum Stage {
    /// The one that there is, and what it is for.
    Current(After),
    New {
        length: usize,
    },
    /// They have to be the same as the first time.
    Again(Code),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    New,
    Remove,
}

/// What came of a step.
pub(crate) enum Given {
    /// More are wanted, or they begin again.
    Going,
    /// It was the right one, for this.
    Right(After),
    /// The device has a new one.
    Saved,
}

impl Asking {
    const fn new(stage: Stage) -> Self {
        Self { stage, steps: [Key::Ok; Code::LONGEST], given: 0, wrong: None, wait: 0 }
    }

    /// Whoever left in the middle of a wait begins it again, or leaving would be the way around it.
    pub fn current(after: After, settings: &Device) -> Self {
        let wait = Code::wait_after(settings.wrong_codes);
        Self { wait, ..Self::new(Stage::Current(after)) }
    }

    pub const fn chosen(length: usize) -> Self {
        Self::new(Stage::New { length })
    }

    /// When it takes steps again, if it takes none now.
    pub const fn wait(&self) -> Option<u32> {
        if self.wait > 0 { Some(self.wait) } else { None }
    }

    pub const fn has_waited(&mut self) {
        self.wait = 0;
    }

    /// What the one that there is was asked for.
    pub const fn after(&self) -> Option<After> {
        if let Stage::Current(after) = self.stage { Some(after) } else { None }
    }

    pub fn length(&self, settings: &Device) -> usize {
        match &self.stage {
            Stage::Current(_) => settings.code.as_ref().map_or(Code::SHORTEST, Code::count),
            Stage::New { length } => *length,
            Stage::Again(first) => first.count(),
        }
    }

    pub fn touch(&mut self, touch: Touch, settings: &mut Device) -> Given {
        // A slow OK is a step like any other.
        let (Touch::Press(key) | Touch::Hold(key @ Key::Ok)) = touch else { return Given::Going };
        if self.wait > 0 || key == Key::Back {
            return Given::Going;
        }
        let length = self.length(settings);
        if let Some(step) = self.steps.get_mut(self.given) {
            *step = key;
            self.given += 1;
        }
        if self.given < length {
            return Given::Going;
        }
        let given = &self.steps[..length];
        match &self.stage {
            Stage::Current(after) => {
                if settings.code.is_some_and(|code| code.is(given)) {
                    settings.wrong_codes = 0;
                    return Given::Right(*after);
                }
                settings.wrong_codes = settings.wrong_codes.saturating_add(1);
                self.wrong = Some(WRONG);
                self.wait = Code::wait_after(settings.wrong_codes);
            }
            Stage::New { .. } => match Code::new(given) {
                Some(first) => *self = Self::new(Stage::Again(first)),
                None => self.wrong = Some(DIFFERENT),
            },
            Stage::Again(first) if first.is(given) => {
                settings.code = Some(*first);
                return Given::Saved;
            }
            Stage::Again(_) => *self = Self { wrong: Some(DIFFERENT), ..Self::chosen(length) },
        }
        self.given = 0;
        Given::Going
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        // Held upright, the heading has one line, and a short word is all that fits.
        let is_upright = sight.settings.turn == Turn::Portrait;
        let (name, heading) = match self.stage {
            Stage::Current(_) if is_upright => ("lock.passcode.current", Both("Current", "Atual")),
            Stage::New { .. } if is_upright => ("lock.passcode.new", Both("New", "Novo")),
            Stage::Again(_) if is_upright => ("lock.passcode.again", Both("Again", "Repita")),
            Stage::Current(_) => ("lock.passcode.current", CURRENT),
            Stage::New { .. } => ("lock.passcode.new", NEW),
            Stage::Again(_) => ("lock.passcode.again", AGAIN),
        };
        let waiting = short!("{} {} s", sight.say(WRONG_WAIT), self.wait.div_ceil(1_000));
        let hint = match self.wrong.filter(|_| self.given == 0) {
            _ if self.wait > 0 => waiting.as_str(),
            Some(wrong) => sight.say(wrong),
            None => sight.say(ARROWS_AND_OK),
        };
        let (length, given) = (self.length(sight.settings), self.given);
        to.passcode(name, &Passcode { heading: sight.say(heading), length, given, refused_for: None, hint });
    }
}
