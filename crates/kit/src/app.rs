// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Line, Signal, Touch, Turn, View};

use crate::{About, Files, Language, Random, Scene};

/// An external app. Its state is all it has: no heap, and nothing of the device.
///
/// A held Back never gets here: it opens the panel of the firmware. A short one goes to [`App::back`].
pub trait App: Sized {
    const ABOUT: About;
    /// Every screen it has, and each one again when it is empty, too full or went wrong.
    const SCENES: &'static [Scene];

    /// `file` is one that the person chose elsewhere, to open with this app. Its name starts with `/`.
    fn open(file: Option<&str>, with: &mut With<'_>) -> Self;

    /// Gives what is on the screen to `show`, once. It may be asked at any time, so it changes nothing.
    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>));

    /// `is_ok` is whether the touch does what the picture says OK does. On a
    /// [`Content::Drawing`](oxiflipper_design::Content::Drawing) the picture says nothing, so it never is.
    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change;

    /// One step back. None is that there is nothing to go back to, and then the app closes.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change>;

    /// What came of a [`Change::Ask`]. The screen that asked is on again.
    fn answered(&mut self, _answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        Change::Returned
    }

    /// When [`App::wake`] is next, by the clock of [`With::now`]. One that is over is now.
    fn wakes(&self) -> Option<u32> {
        None
    }

    /// The time that [`App::wakes`] said is there, or it is a little late. With `now` the app knows how much.
    fn wake(&mut self, _with: &mut With<'_>) -> Change {
        Change::Stay
    }

    /// Something of the firmware covers the screen, such as the panel or the lock. A game stops until the person is
    /// back. A stopwatch goes on, so it does nothing here. It may come more than once.
    fn pause(&mut self, _with: &mut With<'_>) {}

    /// The app closes, whatever the way: the last moment to save. It is not called when the power goes away, so what
    /// must not be lost is saved as it happens.
    fn leave(&mut self, _with: &mut With<'_>) {}

    /// The light of the display stays on, for something else that reads it, such as a code.
    fn keeps_light(&self) -> bool {
        false
    }
}

/// What an app has to work with, each time that it is called.
pub struct With<'a> {
    /// In milliseconds, from a clock that goes round. Compare two with `wrapping_sub`.
    pub now: u32,
    pub language: Language,
    /// How the person holds the device.
    pub turn: Turn,
    pub random: &'a mut Random,
    pub files: &'a mut dyn Files,
}

/// What a touch or the time did. It is what the shell knows, without what only the firmware may say.
#[derive(Clone, PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "there is no heap, and it only goes from the app to the firmware")]
pub enum Change {
    /// Nothing, or nothing that moves on the screen again, such as a page that scrolled.
    Stay,
    /// The same screen went on, as a game does. The display stays lit.
    Progress,
    /// Another thing is selected, or was used, on the same screen.
    Moved,
    /// The keys do something else now, on the same screen. The one that is down has to be pressed again.
    Keys,
    /// The person is told this once, on the same screen.
    Says(Signal),
    /// A new screen.
    Opened,
    /// A screen from before.
    Returned,
    /// The firmware asks the person for this, on a screen of its own, and then calls [`App::answered`].
    Ask(Ask),
}

/// What the firmware asks a person for. It has the keyboard and the list of files, so they are the same everywhere and
/// no app carries them. `title` says what for, in the language of the person.
#[derive(Clone, PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "there is no heap, and it only goes from the app to the firmware")]
pub enum Ask {
    /// Any text but an empty one, with at most this many letters. `text` is there to be changed.
    Text { title: &'static str, longest: usize, text: Line },
    /// A name for a file, without `ends`, which every file of the app has: ".txt". The person is offered another when
    /// it is taken, so a file is never lost to one with the same name. `name` is there to be changed. `own` is the name
    /// of the file on the card, when there is one, and it is not taken by itself.
    Name { title: &'static str, ends: &'static str, name: Line, own: Option<Line> },
    /// One of the files in the folder of the app that end with this. `empty` says how to get one when there is none.
    File { title: &'static str, ends: &'static str, empty: &'static str },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer<'a> {
    Text(&'a str),
    /// Without its ending.
    Name(&'a str),
    /// With its ending, as [`Files`] takes it.
    File(&'a str),
    /// The person went back.
    Nothing,
}
