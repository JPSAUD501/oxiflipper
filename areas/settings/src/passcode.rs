// SPDX-License-Identifier: GPL-3.0-only

//! The passcode, as it is chosen, given twice, and given once more to change it.

use oxiflipper_design::{Icon, Key, Line, Touch, Turn, system::Passcode};
use oxiflipper_ui::{Code, Note, PasscodeAnswer, Settings as Device, Shown, Sight, Sign, Stays, options::NoOptions};

use crate::always::*;

pub(crate) static IS_SAVED: Note<Always> =
    Note::new("lock.passcode.done", Sign::Icon(Icon::Check), PASSCODE, PASSCODE_SAVED, REMEMBER_IT).ok(GOT_IT);
pub(crate) static IS_REMOVED: Note<Always> =
    Note::new("lock.passcode.removed", Sign::Icon(Icon::Check), PASSCODE, PASSCODE_REMOVED, NOTHING_MORE);

/// One time that the steps are given.
#[derive(Stays)]
pub(crate) struct Asking {
    stage: Stage,
    steps: [Key; Code::LONGEST],
    given: usize,
    /// When the last one was.
    touched: u32,
    /// The two times were not the same.
    is_different: bool,
}

#[derive(Clone, Copy, Stays)]
enum Stage {
    /// The one that there is, and what it is for.
    Current(After),
    New {
        length: usize,
    },
    /// They have to be the same as the first time.
    Again(Code),
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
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
        Self { stage, steps: [Key::Ok; Code::LONGEST], given: 0, touched: 0, is_different: false }
    }

    /// What was wrong is counted in the settings, as it is for the lock, so leaving is no way around the wait.
    pub const fn current(after: After) -> Self {
        Self::new(Stage::Current(after))
    }

    pub const fn chosen(length: usize) -> Self {
        Self::new(Stage::New { length })
    }

    /// With this many of its steps given just now.
    pub fn with(mut self, steps: &[Key]) -> Self {
        self.steps.iter_mut().zip(steps).for_each(|(place, step)| *place = *step);
        self.given = steps.len();
        self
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

    /// How many steps are on the display. Those that were wrong go once that is counted, and not before.
    fn given(&self, settings: &Device) -> usize {
        let is_over = self.given == self.length(settings) && !settings.tries.is_checking();
        if is_over { 0 } else { self.given }
    }

    pub fn touch(&mut self, touch: Touch, settings: &mut Device, now: u32) -> Given {
        // A slow OK is a step like any other.
        let (Touch::Press(key) | Touch::Hold(key @ Key::Ok)) = touch else { return Given::Going };
        if key == Key::Back || self.after().is_some() && !settings.tries.takes() {
            return Given::Going;
        }
        self.given = self.given(settings);
        let length = self.length(settings);
        if let Some(step) = self.steps.get_mut(self.given) {
            *step = key;
            (self.given, self.touched) = (self.given + 1, now);
        }
        if self.given < length {
            return Given::Going;
        }
        let given = &self.steps[..length];
        match &self.stage {
            Stage::Current(after) => {
                let is_right =
                    settings.code.is_some_and(|code| settings.tries.give(&code, given) == PasscodeAnswer::Right);
                return if is_right { Given::Right(*after) } else { Given::Going };
            }
            Stage::New { .. } => match Code::new(given) {
                Some(first) => *self = Self::new(Stage::Again(first)),
                None => self.is_different = true,
            },
            Stage::Again(first) if first.is(given) => {
                settings.code = Some(*first);
                return Given::Saved;
            }
            Stage::Again(_) => *self = Self { is_different: true, ..Self::chosen(length) },
        }
        self.given = 0;
        Given::Going
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        // Held upright, the heading has one line, and a short word is all that fits.
        let is_upright = sight.settings.turn == Turn::Portrait;
        let (name, heading) = match self.stage {
            Stage::Current(_) if is_upright => ("lock.passcode.current", CURRENT_SHORT),
            Stage::New { .. } if is_upright => ("lock.passcode.new", NEW),
            Stage::Again(_) if is_upright => ("lock.passcode.again", AGAIN_SHORT),
            Stage::Current(_) => ("lock.passcode.current", CURRENT),
            Stage::New { .. } => ("lock.passcode.new", NEW_PASSCODE),
            Stage::Again(_) => ("lock.passcode.again", AGAIN),
        };
        let (length, given, tries) = (self.length(sight.settings), self.given(sight.settings), &sight.settings.tries);
        let is_current = given == 0 && self.after().is_some();
        let hint = match self.is_different && given == 0 {
            _ if is_current => tries.hint(sight.language(), sight.settings.lock.erase_after_ten),
            true => Line::of(sight.say(DIFFERENT)),
            false => Line::of(sight.say(ARROWS_AND_OK)),
        };
        let refused_for = tries.refused_for().filter(|_| is_current);
        let (heading, hint, waits) = (sight.say(heading), hint.as_str(), tries.wait());
        // Who makes one up sees what was pressed. The one that there is stays a secret.
        let last = given.checked_sub(1).and_then(|at| self.steps.get(at)).map(|key| (*key, self.touched));
        let last = last.filter(|_| self.after().is_none());
        to.passcode(name, &Passcode { heading, length, given, last, refused_for, waits, hint });
    }
}
