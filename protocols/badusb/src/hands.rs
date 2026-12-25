// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hid::{Buttons, Key, Keyboard, Media, Modifiers, Mouse, Report, Slots};

use crate::command::{Chord, Code, Command, Doubt, Fault, Press};

/// All that is pressed at one time.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Pose {
    keyboard: Keyboard,
    buttons: Buttons,
    media: Slots<Media, 2>,
}

/// What still has to be sent for one movement of the hands, such as a key that goes down and up.
///
/// A movement goes out whole. So whoever stops or pauses finds the keys as they were before it or after it.
pub(crate) struct Hands {
    /// After the last of the reports.
    pose: Pose,
    reports: [Report; Self::LONGEST],
    from: usize,
    to: usize,
}

impl Pose {
    fn with_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.keyboard.modifiers |= modifiers;
        self
    }

    /// False when there is no place left for the key.
    fn press(&mut self, chord: Chord) -> bool {
        self.keyboard.modifiers |= chord.modifiers;
        match chord.press {
            Press::Nothing => true,
            Press::Key(key) => self.keyboard.keys.press(key),
            Press::Button(button) => {
                self.buttons = self.buttons | button;
                true
            }
        }
    }

    /// False when some of it was not pressed.
    fn release(&mut self, chord: Chord) -> bool {
        let had_modifiers = self.keyboard.modifiers.contains(chord.modifiers);
        self.keyboard.modifiers = self.keyboard.modifiers.without(chord.modifiers);
        let had_rest = match chord.press {
            Press::Nothing => true,
            Press::Key(key) => self.keyboard.keys.release(key),
            Press::Button(button) => {
                let had_button = self.buttons.contains(button);
                self.buttons = self.buttons.without(button);
                had_button
            }
        };
        had_modifiers && had_rest
    }

    /// What the script holds after this command. The error says why the command cannot be carried out with what is held
    /// before it.
    pub fn after(mut self, command: &Command) -> Result<(Self, Option<Doubt>), Fault> {
        let fits = |chords: &[Chord]| {
            let mut pose = self;
            if chords.iter().all(|chord| pose.press(*chord)) { Ok(pose) } else { Err(Fault::TooManyKeys) }
        };
        let mut doubt = None;
        match command {
            Command::Hold(chord) => self = fits(&[*chord])?,
            Command::Release(_) if self == Self::default() => return Err(Fault::NothingHeld),
            Command::Release(chord) => doubt = (!self.release(*chord)).then_some(Doubt::NotHeld),
            Command::Tap(chord) | Command::Globe(chord) => {
                fits(&[*chord])?;
            }
            Command::SysRq(key) => {
                fits(&[Chord::key(Key::PRINT_SCREEN), Chord::key(*key)])?;
            }
            Command::Text(_) | Command::AltCode(_) => {
                fits(&[Chord::key(ANY)])?;
            }
            _ => {}
        }
        Ok((self, doubt))
    }
}

/// No script can hold a key of the keypad, so it stands for any that is not held.
const ANY: Key = match Key::keypad(0) {
    Some(key) => key,
    None => Key::A,
};

impl Hands {
    /// Num Lock, and then the longest number of a letter with Alt around it.
    const LONGEST: usize = 2 + 1 + 2 * Code::MOST_DIGITS + 1;

    pub fn new() -> Self {
        let nothing = Report::Keyboard(Keyboard::default());
        Self { pose: Pose::default(), reports: [nothing; Self::LONGEST], from: 0, to: 0 }
    }

    pub fn next(&mut self) -> Option<Report> {
        if self.from == self.to {
            (self.from, self.to) = (0, 0);
            return None;
        }
        let report = self.reports.get(self.from).copied();
        self.from += 1;
        report
    }

    pub const fn are_still(&self) -> bool {
        self.from == self.to
    }

    fn push(&mut self, report: Report) {
        if let Some(slot) = self.reports.get_mut(self.to) {
            *slot = report;
            self.to += 1;
        }
    }

    /// Goes from one pose to the other. Only what is new is sent.
    pub fn take(&mut self, pose: Pose) {
        let before = core::mem::replace(&mut self.pose, pose);
        if pose.keyboard != before.keyboard {
            self.push(Report::Keyboard(pose.keyboard));
        }
        if pose.buttons != before.buttons {
            self.push(Report::Mouse(Mouse { buttons: pose.buttons, ..Mouse::default() }));
        }
        if pose.media != before.media {
            self.push(Report::Media(pose.media));
        }
    }

    /// Presses and lets go, and holds after it what was held before. What is held already is let go of first, because the
    /// computer would not see it otherwise.
    pub fn tap(&mut self, held: Pose, chord: Chord) {
        let tapped = match chord.press {
            Press::Nothing => chord,
            press => Chord { modifiers: Modifiers::NONE, press },
        };
        let mut pressed = held;
        if pressed.release(tapped) {
            self.take(pressed);
        } else {
            pressed = held;
        }
        // Clicks come in reports of their own, so the modifiers go down before them and up after them.
        let is_click = matches!(chord.press, Press::Button(_));
        if is_click {
            self.take(pressed.with_modifiers(chord.modifiers));
        }
        pressed.press(chord);
        self.take(pressed);
        if is_click {
            self.take(held.with_modifiers(chord.modifiers));
        }
        self.take(held);
    }

    pub fn tap_media(&mut self, held: Pose, media: Media) {
        let mut pressed = held;
        pressed.media.press(media);
        self.take(pressed);
        self.take(held);
    }

    pub fn tap_with_globe(&mut self, held: Pose, chord: Chord) {
        let mut globe = held;
        globe.media.press(Media::GLOBE);
        self.take(globe);
        self.tap(globe, chord);
        self.take(held);
    }

    /// The keys have to go down one after the other, and all be down in the end.
    pub fn ask_system(&mut self, held: Pose, key: Key) {
        let mut pressed = held.with_modifiers(Modifiers::LEFT_ALT);
        pressed.press(Chord::key(Key::PRINT_SCREEN));
        self.take(pressed);
        pressed.press(Chord::key(key));
        self.take(pressed);
        self.take(held);
    }

    pub fn type_code(&mut self, held: Pose, code: Code) {
        let alt = held.with_modifiers(Modifiers::LEFT_ALT);
        self.take(alt);
        for digit in code.keys() {
            self.tap(alt, Chord::key(digit));
        }
        self.take(held);
    }

    /// Moves the mouse or turns its wheel with the buttons as they are.
    pub fn roll(&mut self, x: i8, y: i8, wheel: i8) {
        self.push(Report::Mouse(Mouse { buttons: self.pose.buttons, x, y, wheel }));
    }
}
