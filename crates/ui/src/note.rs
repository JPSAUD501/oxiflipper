// SPDX-License-Identifier: GPL-3.0-only

//! A screen that says one thing, as data: a picture, a line in large letters, what comes under it, and what the keys do.
//! An area has a table of these in the place of code that puts each one together, and one function shows them all.
//!
//! ```
//! use oxiflipper_design::Icon;
//! use oxiflipper_ui::{Both, Note, Sign};
//!
//! static NO_CARD: Note<Both> = Note::new(
//!     "card.missing",
//!     Sign::Icon(Icon::SdCard),
//!     Both("SD card", "Cartão SD"),
//!     Both("No SD card", "Sem cartão SD"),
//!     Both("Put one in", "Coloque um"),
//! )
//! .ok(Both("Try again", "Repetir"));
//! ```

use oxiflipper_design::{Act, Action, Content, Icon, Label, Message, Picture, Progress, View};

use crate::{
    shown::Shown,
    words::{Language, Spoken},
};

/// A picture that needs nothing that is only known later.
#[derive(Clone, Copy)]
pub enum Sign {
    Icon(Icon),
    Act(Act),
    /// Nothing is there: see [`Picture::Dolphin`].
    Dolphin,
}

impl Sign {
    const fn picture(self) -> Picture<'static> {
        match self {
            Self::Icon(icon) => Picture::Icon(icon),
            Self::Act(act) => Picture::Act(act),
            Self::Dolphin => Picture::Dolphin,
        }
    }
}

/// What is said, without the screen around it: why a list is empty, for one.
#[derive(Clone, Copy)]
pub struct Remark<Word> {
    pub sign: Sign,
    pub heading: Word,
    pub body: Word,
}

impl<Word: Spoken + Copy> Remark<Word> {
    pub fn message(&self, language: Language) -> Message<'static> {
        let [heading, body] = [self.heading, self.body].map(|words| words.within(language));
        Message { picture: self.sign.picture(), heading, body, progress: None }
    }
}

/// How much a press of OK counts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Counts {
    AsAny,
    /// See [`Action::commits`].
    Commits,
    /// See [`Action::harmless`].
    Harmless,
}

/// A whole screen.
#[derive(Clone, Copy)]
pub struct Note<Word> {
    /// Its name for a program: see [`Shown`].
    name: &'static str,
    /// Without one the screen is about a thing, and whoever shows it says its name.
    title: Option<Word>,
    remark: Remark<Word>,
    ok: Option<(Word, Counts)>,
    /// What these do: see [`View`].
    pub right: Option<Word>,
    pub back: Option<Word>,
    pub more: Option<Word>,
}

/// What is only known when it is shown, each in the place of what the note says.
#[derive(Clone, Copy, Default)]
pub struct Now<'a> {
    pub title: Option<Label<'a>>,
    pub picture: Option<Picture<'a>>,
    pub heading: Option<&'a str>,
    pub body: Option<&'a str>,
    pub progress: Option<Progress>,
}

impl<Word: Copy> Note<Word> {
    pub const fn new(name: &'static str, sign: Sign, title: Word, heading: Word, body: Word) -> Self {
        Self { title: Some(title), ..Self::of_thing(name, sign, heading, body) }
    }

    /// Its title is the name of what it is about.
    pub const fn of_thing(name: &'static str, sign: Sign, heading: Word, body: Word) -> Self {
        let remark = Remark { sign, heading, body };
        Self { name, title: None, remark, ok: None, right: None, back: None, more: None }
    }

    pub const fn ok(self, words: Word) -> Self {
        Self { ok: Some((words, Counts::AsAny)), ..self }
    }

    /// It cannot be taken back.
    pub const fn commits(self, words: Word) -> Self {
        Self { ok: Some((words, Counts::Commits)), ..self }
    }

    pub const fn harmless(self, words: Word) -> Self {
        Self { ok: Some((words, Counts::Harmless)), ..self }
    }

    pub const fn right(self, words: Word) -> Self {
        Self { right: Some(words), ..self }
    }

    pub const fn back(self, words: Word) -> Self {
        Self { back: Some(words), ..self }
    }

    pub const fn more(self, words: Word) -> Self {
        Self { more: Some(words), ..self }
    }

    /// OK does nothing here, because what it would open is not on this device.
    pub const fn without_ok(self) -> Self {
        Self { ok: None, ..self }
    }
}

impl<Word: Spoken + Copy> Note<Word> {
    pub fn show(&self, now: &Now<'_>, to: &mut Shown<'_>, language: Language) {
        let say = |words: Option<Word>| words.map(|words| words.within(language));
        let ok = self.ok.map(|(words, counts)| (words.within(language), counts));
        let keys = [self.right, self.back, self.more].map(say);
        put(self.name, say(self.title), &self.remark.message(language), ok, keys, now, to);
    }
}

fn put(
    name: &'static str,
    title: Option<&'static str>,
    message: &Message<'static>,
    ok: Option<(&'static str, Counts)>,
    [right, back, more]: [Option<&'static str>; 3],
    now: &Now<'_>,
    to: &mut Shown<'_>,
) {
    let message = Message {
        picture: now.picture.unwrap_or(message.picture),
        heading: now.heading.unwrap_or(message.heading),
        body: now.body.unwrap_or(message.body),
        progress: now.progress,
    };
    let title = now.title.unwrap_or_else(|| title.unwrap_or_default().into());
    let mut view = View::new(title, Content::Message(message));
    view.action = ok.map(|(words, counts)| {
        let action = Action::press(words);
        match counts {
            Counts::AsAny => action,
            Counts::Commits => action.commits(),
            Counts::Harmless => action.harmless(),
        }
    });
    view.right = right.map(Action::press);
    (view.back, view.more) = (back, more);
    to.view(name, &view);
}
