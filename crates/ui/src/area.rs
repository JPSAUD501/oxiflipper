// SPDX-License-Identifier: GPL-3.0-only

//! What an area of the device is: its place in the menu, its screens, its words, its settings, its work and what a
//! program can ask of it, in one definition. The keys, a paired agent, a shortcut and a script all go through it, so none
//! of them can be forgotten. How to add one is in docs/architecture/areas.md.

use oxiflipper_design::{Icon, Line, Touch};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request};

use crate::{
    app::{Change, Nature},
    options::{NoOptions, Options},
    shell::Settings,
    shown::Shown,
    words::{Both, Language},
    work::{NoWork, Told, Work},
};

/// What the rest of the device knows about an area without running it.
#[derive(Clone, Copy)]
pub struct Card {
    /// The same in every language, and never another one: "infrared". The names of its screens begin with it.
    pub name: &'static str,
    pub title: Both,
    pub icon: Icon,
    pub is_in_menu: bool,
    /// What can be done with it without going through its screens: a shortcut, a script and a program open these by name.
    pub entries: &'static [Entry],
    /// The ends of the names of the files that it opens: ".ir".
    pub files: &'static [&'static str],
    /// What a program can ask of it by name. Two areas may have the same one, each for its own files.
    pub operations: &'static [Operation],
}

/// A screen that can be opened from anywhere.
#[derive(Clone, Copy)]
pub struct Entry {
    /// The name of the screen: "learn".
    pub name: &'static str,
    pub words: Both,
}

impl Card {
    /// Whether it opens this file.
    pub fn opens(&self, path: &str) -> bool {
        is_one_of(self.files, path)
    }
}

fn is_one_of(ends: &[&str], path: &str) -> bool {
    let path = path.as_bytes();
    ends.iter().any(|end| {
        path.len().checked_sub(end.len()).is_some_and(|start| path[start..].eq_ignore_ascii_case(end.as_bytes()))
    })
}

/// Where to open an area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To<'a> {
    /// From the menu.
    Start,
    /// One of the [`Entry`]s of its card.
    Entry(&'a str),
    /// A file that its card says it opens.
    File(&'a str),
    /// The person picks something for another area. One area does this for all of them, and the others do not open.
    Pick(&'a Pick),
}

/// What an area lets the person pick on the card.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pick {
    /// What it is for: "Which remote".
    pub title: Both,
    /// The ends of the names of the files that it can be: ".ir".
    pub files: &'static [&'static str],
    /// Whether it can be a folder.
    pub takes_folder: bool,
    /// Where to begin.
    pub folder: Line,
}

impl Pick {
    pub fn takes(&self, path: &str) -> bool {
        is_one_of(self.files, path)
    }
}

/// What an area has at hand when something is done in it.
pub struct Around<'a, O> {
    pub options: &'a mut O,
    settings: &'a mut Settings,
    pub now: u32,
    cards: &'static [&'static Card],
}

impl<'a, O> Around<'a, O> {
    pub fn new(options: &'a mut O, settings: &'a mut Settings, now: u32, cards: &'static [&'static Card]) -> Self {
        Self { options, settings, now, cards }
    }

    /// Those of the device.
    pub const fn settings(&self) -> &Settings {
        self.settings
    }

    /// Only an area about the device itself changes them.
    pub const fn change_device(&mut self) -> &mut Settings {
        self.settings
    }

    /// The areas that the menu shows, in its order.
    pub fn menu(&self) -> impl Iterator<Item = &'static Card> + Clone + use<O> {
        menu(self.cards)
    }
}

/// What an area has at hand when it is shown.
pub struct Sight<'a, O> {
    pub options: &'a O,
    pub settings: &'a Settings,
    cards: &'static [&'static Card],
}

impl<'a, O> Sight<'a, O> {
    pub const fn new(options: &'a O, settings: &'a Settings, cards: &'static [&'static Card]) -> Self {
        Self { options, settings, cards }
    }

    /// In the language of the person.
    pub const fn say(&self, words: Both) -> &'static str {
        words.of(self.settings.language)
    }

    pub const fn language(&self) -> Language {
        self.settings.language
    }

    /// The areas that the menu shows, in its order.
    pub fn menu(&self) -> impl Iterator<Item = &'static Card> + Clone + use<O> {
        menu(self.cards)
    }
}

fn menu(cards: &'static [&'static Card]) -> impl Iterator<Item = &'static Card> + Clone {
    cards.iter().copied().filter(|card| card.is_in_menu)
}

/// What came of a touch, the time or a work.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the route in")]
pub enum Step {
    Here(Change),
    /// Back from its first screen, to whoever opened it.
    Leave,
    /// The same, with the path that the person picked, for an area that was opened with [`To::Pick`].
    Give(Line),
    /// Another area comes over this one, which hears with [`Area::returned`] what came of it. Nothing may go on here.
    /// It only comes of a touch, because nothing opens over what the person sees by itself.
    Go(Route),
}

impl From<Change> for Step {
    fn from(change: Change) -> Self {
        Self::Here(change)
    }
}

/// The way to another area. No area knows another one, so it has only a name, a file or what is wanted.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Route {
    /// "infrared", or one of its entries, "infrared.learn".
    Area(&'static str),
    /// To the area that opens this file.
    File(Line),
    Pick(Pick),
}

/// What came of a [`Step::Go`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Returned<'a> {
    /// The person came back, and picked nothing. This is also what comes after something that a program opened over the
    /// area, which it did not ask for.
    Left,
    /// The path of what the person picked.
    Picked(&'a str),
    /// It did not open. [`ProblemCode::NotFound`] is for what this device does not have, and
    /// [`ProblemCode::TooManyOpen`] for too many areas that are open already.
    NotOpened(ProblemCode),
}

/// One area, and where the person is in it. The value is the whole of it: it is made when the area opens and is gone
/// when the person leaves.
///
/// Everything here is asked by the shell, which has the rules that no screen can forget. What each method is for is what
/// it is for in an [`App`](crate::App).
pub trait Area: Sized {
    const CARD: Card;
    type Options: Options + Default;
    /// What its screens want done. [`NoWork`] when there is nothing.
    type Work: Work;
    /// What its work finds, as values: a screen never waits for a pin.
    type Found;
    /// What its works keep for the next one and is too large for a screen: the timings of a signal that was heard, until
    /// it is sent or saved. Only what is whole counts in there, because a work can be over at any time. Whoever does the
    /// work has it, and gives an empty one to each area that opens. See [`Rooms`](crate::Rooms). It is `()` when there
    /// is nothing.
    type Held: Default;

    /// There is none when it does not have this, as when a file is not what its name says.
    fn open(to: To<'_>, around: &mut Around<'_, Self::Options>) -> Option<Self>;

    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Self::Options>);

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, Self::Options>) -> Step;

    fn end(&mut self) -> Step {
        Change::Stay.into()
    }

    fn stop(&mut self) -> Step {
        Change::Stay.into()
    }

    fn work(&self) -> Option<Self::Work> {
        None
    }

    /// This work begins now. It may have begun before: when something came over the screen it was over there, and it
    /// begins from its start when the screen is on again. So whatever the work gives again goes away here, such as the
    /// first files of a folder. What it gives only once stays, such as a key that was learned.
    fn begins(&mut self, _: &Self::Work) {}

    fn heard(&mut self, _: &Self::Work, _: Told<Self::Found>) -> Step {
        Change::Stay.into()
    }

    /// The area is on again, after another one was over it. One that goes to a file or lets the person pick has to have an
    /// answer for each [`Returned`]: whether something opens is not for it to know.
    fn returned(&mut self, with: Returned<'_>) -> Step {
        debug_assert!(!matches!(with, Returned::NotOpened(_)), "nothing says so to the person");
        Change::Returned.into()
    }

    /// Whether something in here would be lost with it, and does not come again when somebody asks for it: a remote that
    /// was learned, a card that was read, a text that was typed. No program closes the area then.
    fn is_unsaved(&self) -> bool;

    /// One of the operations of its card. The area opens where its screen shows that, with the same work as if the person
    /// had gone there.
    fn ask(_: &Request<'_>, _: &mut Around<'_, Self::Options>) -> Result<Self, ProblemCode> {
        Err(ProblemCode::Unsupported)
    }

    /// What the last work gave, for the program that asked for it. Whoever answers it asks as soon as the work is over,
    /// because the screen may be gone after that.
    fn found(&self) -> JobFound<'_> {
        JobFound::Unknown
    }

    /// Gives each of its screens with made-up things in it, for the pictures of the documentation and the checks that go
    /// over all of them. The words say what is special about it, such as "empty", or are empty.
    fn scenes(give: &mut dyn FnMut(&'static str, Self));
}

/// An area that is not begun. The device shows nothing of it.
pub enum Planned {}

impl Area for Planned {
    const CARD: Card = Card {
        name: "",
        title: Both("", ""),
        icon: Icon::Warning,
        is_in_menu: false,
        entries: &[],
        files: &[],
        operations: &[],
    };
    type Options = NoOptions;
    type Work = NoWork;
    type Found = NoWork;
    type Held = ();

    fn open(_: To<'_>, _: &mut Around<'_, NoOptions>) -> Option<Self> {
        None
    }

    fn show(&self, _: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
        match *self {}
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut Around<'_, NoOptions>) -> Step {
        match *self {}
    }

    fn is_unsaved(&self) -> bool {
        match *self {}
    }

    fn scenes(_: &mut dyn FnMut(&'static str, Self)) {}
}
