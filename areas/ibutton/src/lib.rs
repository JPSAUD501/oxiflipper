// SPDX-License-Identifier: GPL-3.0-only

//! Contact keys: what is on the pins is read, a saved one opens, and either can be used at a reader or copied onto
//! another key. One can also be typed by hand.
//!
//! It is begun and not finished, so the device does not show it yet: its jobs run over the pins in
//! `firmware/examples/ibutton_test.rs`, and no task of the firmware starts them.

#![no_std]
#![forbid(unsafe_code)]

use core::mem;

use oxiflipper_design::{
    Alphabet, Icon, Key as Button, Keyboard, LONGEST, Line, Scroll, Signal, Text, Touch, Turn, Typing, leap,
};
use oxiflipper_files::Error;
use oxiflipper_ibutton::{Dallas, Key, Model, Protocol, Rom};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request};
use oxiflipper_ui::{
    Answer, Area, Around, At, Card, CardTrouble, Change, Choice as _, Ending, Entry, Errand, Language, Nature,
    Returned, Route, Says, Shown, Sight, Spot, Step, Target, Thing, Title, To, Told, options,
};

mod asked;
mod doing;
mod pins;
mod scenes;
mod show;
mod subject;
mod words;
mod work;

use asked::{Copied, Devices, id_of};
pub use doing::{Bench, Shelf};
pub use subject::Kind;
use subject::{DRAFT, Subject, bytes_of, make, number_only, path_of};
use words as w;
pub use work::{Edit, End, Found, NAMES, New, Piece, Seen, WINDOW, What, Which, Work};

options! {
    pub struct Options {
        /// What the last key that was typed is.
        pub kind: Kind = Kind::Ds1990 => w::TYPE,
    }
}

pub struct Ibutton {
    screen: Screen,
    began: Began,
    /// There is none until one was read, typed or opened.
    subject: Option<Subject>,
    /// Whether the draft has what is new, so that nothing is lost with this. There is no answer until somebody tried.
    is_kept: Option<bool>,
    /// Which of the keys that were there it is, and of how many.
    place: (u8, u8),
    devices: Devices,
    /// It was chosen among all that are on the pins, and the way back leads there.
    is_from_list: bool,
    /// What is wrong with the last file that did not open.
    fault: Option<Error>,
    copied: Copied,
    /// How often a reader asked for the number, the last time that it was used.
    served: u32,
    /// Another key is at the reader too, so nobody gets a number.
    is_crowded: bool,
    /// The number of the last key that was read, as a program gets it.
    id: Text<16>,
    /// What a program asked for here, until the person does something.
    asked: Option<Operation>,
}

/// Where the person came in, and goes out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Began {
    Read,
    Pins,
    Add,
    File,
    /// It was read or typed some time before.
    Draft,
}

#[allow(clippy::large_enum_variant, reason = "there is one, and no heap to put the texts in")]
enum Screen {
    Read {
        which: Which,
        seen: Seen,
    },
    /// What to read.
    Kinds {
        selected: usize,
    },
    Unsure {
        rom: Rom,
    },
    Search {
        selected: usize,
        going: Option<Seconds>,
    },
    /// What the key is that somebody is about to type.
    Types {
        selected: usize,
        /// A program wants the list of them.
        is_asked: bool,
    },
    Found {
        selected: usize,
    },
    /// All that can be done with the key.
    Menu {
        selected: usize,
    },
    Names {
        selected: usize,
        numbers: Option<[u16; NAMES]>,
        language: Language,
    },
    Naming {
        keyboard: Keyboard,
    },
    Keeping {
        keep: Keep,
        /// Another key has the name, and this one is free.
        taken: Option<Line>,
        /// What the file has by now, and its revision. The key is only that one once the work is over, because until
        /// then the work is about what it was.
        made: Option<(Key, u32)>,
    },
    Saved {
        is_new: bool,
    },
    NotSaved {
        why: ProblemCode,
        /// There is none when not even the names could be read.
        keep: Option<Keep>,
    },
    Opening {
        then: Then,
    },
    /// A program on the other end of the cable has the keys, and says which one to be.
    Linked,
    Ready,
    Using {
        /// 0 is until the person stops it.
        seconds: u32,
        /// It was opened for this alone.
        is_all: bool,
    },
    /// The device was too late for a key that talks by itself, so a reader heard half of its number.
    CutOff {
        seconds: u32,
        is_all: bool,
    },
    Details {
        scroll: Scroll,
        is_from_menu: bool,
    },
    CopyReady {
        part: Part,
        there: Option<Rom>,
        /// Another key came after the OK, and it was left as it is.
        was_other: bool,
    },
    Copying,
    /// The memory goes over.
    Filling {
        done: u32,
        total: u32,
        is: Filling,
    },
    Stopped {
        done: u32,
        total: u32,
    },
    Ended {
        part: Part,
        end: End,
    },
    Data {
        /// The first byte of the line that OK changes.
        line: usize,
        window: Option<Window>,
        /// A program wants the part from here on, and not the one around the line.
        from: Option<u32>,
    },
    Bytes {
        keyboard: Keyboard,
        of: Typed,
        /// The person knows that no real key has this number, and wants it.
        is_meant: bool,
    },
    Broken {
        why: Why,
        /// The key is as good as before, and the person goes on with it.
        is_still_there: bool,
    },
    Fault {
        error: Error,
        scroll: Scroll,
    },
}

/// None is until the person stops it, and 0 is once.
type Seconds = Option<u32>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    Ready,
    Found,
    Details,
}

/// What of a key goes to another one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Number,
    Memory,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filling {
    Going,
    Away,
    /// Another key is in the place of the one that is written.
    Other,
}

/// What is typed on the keyboard for bytes.
#[derive(Clone, Copy)]
enum Typed {
    New(Kind),
    /// Of the saved one.
    Number,
    /// From here on in the memory.
    Line(usize),
}

#[derive(Clone, Copy)]
enum Why {
    File(Error),
    Code(ProblemCode),
}

/// What is being written to the card, or into the memory of a key that is not saved.
#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
enum Keep {
    New {
        path: Line,
        by: By,
    },
    Edit {
        edit: Edit,
        /// Where in the memory it is, when it is there.
        line: Option<usize>,
    },
}

/// How a new key got its name, which says what to do when that is taken.
#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    List,
    Keyboard,
    Program { is_numbered: bool },
}

/// The part of the memory that is at hand.
struct Window {
    from: usize,
    bytes: [u8; WINDOW],
}

/// A row of the menu of a key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    Copy,
    CopyMemory,
    Number,
    Memory,
    Details,
    Again,
    Rename,
    Favorite,
    MoveTo,
    Delete,
}

const OF_NEW: &[Does] = &[Does::Copy, Does::CopyMemory, Does::Memory, Does::Details, Does::Again];
const OF_SAVED: &[Does] = &[
    Does::Copy,
    Does::CopyMemory,
    Does::Number,
    Does::Memory,
    Does::Rename,
    Does::Favorite,
    Does::MoveTo,
    Does::Delete,
];

/// How many bytes of a memory are typed at once.
const LINE: usize = 8;
/// How many Left and Right go over.
const PAGE: usize = 32;

/// How many digits the number of such a key has. The check can be left out.
const fn lengths(kind: Protocol) -> &'static [usize] {
    match kind {
        Protocol::Dallas(_) => &[14, 16],
        Protocol::Cyfral => &[4],
        Protocol::Metakom => &[8],
    }
}

impl Ibutton {
    fn new(began: Began, screen: Screen) -> Self {
        Self {
            screen,
            began,
            subject: None,
            is_kept: None,
            place: (1, 1),
            devices: Devices::NONE,
            is_from_list: false,
            fault: None,
            copied: Copied::over(None),
            served: 0,
            is_crowded: false,
            id: Text::default(),
            asked: None,
        }
    }

    const fn read(which: Which) -> Screen {
        Screen::Read { which, seen: Seen::Nothing }
    }

    fn types(kind: Kind) -> Screen {
        Screen::Types { selected: Kind::ALL.iter().position(|other| *other == kind).unwrap_or(0), is_asked: false }
    }

    const fn data(line: usize) -> Screen {
        Screen::Data { line, window: None, from: None }
    }

    const fn copy_ready(part: Part) -> Screen {
        Screen::CopyReady { part, there: None, was_other: false }
    }

    const fn names(language: Language) -> Screen {
        Screen::Names { selected: 0, numbers: None, language }
    }

    const fn keeping(keep: Keep) -> Screen {
        Screen::Keeping { keep, taken: None, made: None }
    }

    fn saved(path: Line, screen: Screen) -> Self {
        Self { subject: Some(Subject::saved(path)), ..Self::new(Began::File, screen) }
    }

    fn opening(path: Line) -> Self {
        if path.as_str() == DRAFT {
            let screen = Screen::Opening { then: Then::Found };
            return Self { subject: Some(Subject::saved(path)), ..Self::new(Began::Draft, screen) };
        }
        Self::saved(path, Screen::Opening { then: Then::Ready })
    }

    fn key(&self) -> Option<Key> {
        self.subject.as_ref()?.key()
    }

    fn path(&self) -> Option<&Line> {
        self.subject.as_ref()?.path()
    }

    /// What a program said itself, it still has. All else is only here.
    const fn is_ours(&self) -> bool {
        matches!(self.asked, None | Some(Operation::TagRead))
    }

    fn what(&self) -> Option<What> {
        self.subject.as_ref().map(Subject::what)
    }

    /// The size of its memory.
    fn memory(&self) -> usize {
        self.subject.as_ref().map_or(0, Subject::memory)
    }

    /// Where the person has the key in their hand.
    fn base(&self) -> Screen {
        if self.path().is_some() { Screen::Ready } else { Screen::Found { selected: 0 } }
    }

    fn details(&self, is_from_menu: bool) -> Screen {
        match self.key() {
            Some(_) => Screen::Details { scroll: Scroll::default(), is_from_menu },
            None => Screen::Opening { then: Then::Details },
        }
    }

    /// What can be done with this key. What does not fit it is not there.
    fn menu(&self) -> impl Iterator<Item = Does> + Clone + use<> {
        let can_be_copied = self.subject.as_ref().is_some_and(Subject::can_be_copied);
        let (has_memory, is_typed) = (self.memory() > 0, self.began == Began::Add);
        let all = if self.path().is_some() { OF_SAVED } else { OF_NEW };
        all.iter().copied().filter(move |does| match does {
            Does::Copy => can_be_copied,
            Does::CopyMemory | Does::Memory => has_memory,
            Does::Again => !is_typed,
            _ => true,
        })
    }

    /// The menu on the row that led away from it.
    fn menu_on(&self, does: Does) -> Screen {
        Screen::Menu { selected: self.menu().position(|other| other == does).unwrap_or(0) }
    }

    fn is_own(&self, rom: Rom) -> bool {
        matches!(self.key(), Some(Key::Dallas(key)) if key.rom == rom)
    }

    /// Whether what goes over has a place in this one.
    fn is_alike(&self, part: Part, rom: Rom) -> bool {
        match (part, self.key()) {
            (Part::Number, _) => true,
            (Part::Memory, Some(Key::Dallas(key))) => key.model == Model::of_family(rom.family()),
            (Part::Memory, _) => false,
        }
    }

    /// The key that OK writes to.
    fn target(&self, part: Part, there: Option<Rom>, was_other: bool) -> Option<Rom> {
        there.filter(|rom| !was_other && !self.is_own(*rom) && self.is_alike(part, *rom))
    }

    /// Where the part of the memory begins that is around the line.
    fn wanted(&self, line: usize, from: Option<u32>) -> usize {
        let around = (line / 64 * 64).saturating_sub(64).min(self.memory().saturating_sub(WINDOW));
        from.map_or(around, |from| from as usize)
    }

    /// One in the list of all that are on the pins.
    fn choose(&mut self, rom: Rom) -> Step {
        (self.is_from_list, self.place) = (true, (1, 1));
        let has_memory = rom.is_right() && Dallas::of(rom).model.memory().is_some();
        self.subject = (!has_memory).then(|| Subject::New(New::Bare(number_only(rom))));
        self.is_kept = None;
        self.screen = match has_memory {
            true => Self::read(Which::This(rom)),
            false if rom.is_right() => Screen::Found { selected: 0 },
            false => Screen::Unsure { rom },
        };
        Change::Opened.into()
    }

    /// The keyboard for these bytes, with what they are now.
    fn keyboard(&self, of: Typed) -> Option<Screen> {
        let (lengths, now): (&'static [usize], Line) = match of {
            Typed::New(kind) => {
                (lengths(kind.protocol()), kind.family().map_or(Line::default(), |family| w::digits(&[family])))
            }
            Typed::Number => {
                let key = self.key()?;
                let number = match &key {
                    // A right check follows what is typed, so it is not there to be typed over.
                    Key::Dallas(key) if key.rom.is_right() => key.rom.0.get(..7)?,
                    _ => key.bytes(),
                };
                (lengths(key.protocol()), w::digits(number))
            }
            Typed::Line(line) => {
                let Screen::Data { window: Some(window), .. } = &self.screen else { return None };
                let at = line.checked_sub(window.from)?;
                (&[2 * LINE], w::digits(window.bytes.get(at..at + LINE)?))
            }
        };
        let keyboard = Keyboard::new(Alphabet::Hex, 2 * LINE).with_lengths(lengths).with_text(now.as_str())?;
        Some(Screen::Bytes { keyboard, of, is_meant: false })
    }

    fn do_row(&mut self, does: Does, around: &mut Around<'_, '_, Options>) -> Step {
        let screen = match does {
            Does::Copy => Some(Self::copy_ready(Part::Number)),
            Does::CopyMemory => Some(Self::copy_ready(Part::Memory)),
            Does::Number => self.keyboard(Typed::Number),
            Does::Memory => Some(Self::data(0)),
            Does::Details => Some(self.details(true)),
            Does::Again => Some(Self::read(match self.key() {
                Some(Key::Dallas(key)) if self.place.1 > 1 => Which::After(key.rom),
                Some(Key::Dallas(key)) if self.is_from_list => Which::This(key.rom),
                _ => Which::Any,
            })),
            Does::Rename | Does::MoveTo | Does::Delete => return self.go(does),
            Does::Favorite => {
                let Some(target) = self.path().cloned().map(Target::Thing) else { return Change::Stay.into() };
                let favorites = around.favorites();
                let is_done = match favorites.row(&target) {
                    Some(_) => favorites.remove(&target).is_ok(),
                    None => favorites.add(target, None).is_ok(),
                };
                return if is_done { Change::Moved } else { Change::Heard(Signal::Failed) }.into();
            }
        };
        let Some(screen) = screen else { return Change::Stay.into() };
        self.screen = screen;
        Change::Opened.into()
    }

    /// What another area does for all of them.
    fn go(&self, does: Does) -> Step {
        let (Some(subject), Some(path)) = (&self.subject, self.path()) else { return Change::Stay.into() };
        let title = subject.title();
        let name = match (does, self.key()) {
            (Does::Delete, Some(key)) => {
                Line::from_format(format_args!("{}, {}", title.as_str(), w::name_of(&key).as_str()))
            }
            _ => title,
        };
        let thing = Thing { path: path.clone(), name, parts: &[] };
        Step::Go(Route::Errand(match does {
            Does::Delete => Errand::Delete(thing),
            Does::MoveTo => Errand::Place(thing),
            _ => Errand::Name(thing),
        }))
    }

    fn do_ok(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        let language = around.settings().language;
        self.screen = match &self.screen {
            Screen::Kinds { selected: 0 } => Self::read(Which::Any),
            Screen::Kinds { .. } => {
                self.devices = Devices::NONE;
                Screen::Search { selected: 0, going: Some(None) }
            }
            Screen::Unsure { .. } => {
                self.subject = None;
                Self::read(Which::Any)
            }
            Screen::Search { selected, .. } => match self.devices.get(*selected) {
                Some((rom, _)) => return self.choose(rom),
                None => Screen::Search { selected: 0, going: Some(None) },
            },
            Screen::Types { selected, .. } => {
                let Some(kind) = Kind::ALL.get(*selected).copied() else { return Change::Stay.into() };
                around.options.kind = kind;
                let Some(screen) = self.keyboard(Typed::New(kind)) else { return Change::Stay.into() };
                screen
            }
            Screen::Found { selected: 0 } => Self::names(language),
            Screen::Found { selected: 1 } | Screen::Ready => Screen::Using { seconds: 0, is_all: false },
            Screen::CutOff { seconds, is_all } => Screen::Using { seconds: *seconds, is_all: *is_all },
            Screen::Found { .. } => Screen::Menu { selected: 0 },
            Screen::Menu { selected } => {
                let does = self.menu().nth(*selected);
                return does.map_or(Change::Stay.into(), |does| self.do_row(does, around));
            }
            Screen::Names { selected, numbers: Some(numbers), .. } => match (numbers.get(*selected), self.key()) {
                (Some(number), Some(key)) => {
                    let name = w::proposed(*selected, key.protocol(), *number, language);
                    return self.name(name.as_str(), By::List);
                }
                _ => Screen::Naming { keyboard: Keyboard::new(Alphabet::File, LONGEST) },
            },
            Screen::NotSaved { keep: None, .. } => Self::names(language),
            Screen::NotSaved { keep: Some(keep), .. } => Self::keeping(keep.clone()),
            Screen::Details { .. } if self.path().is_some() => Screen::Menu { selected: 0 },
            Screen::Details { .. } => Self::names(language),
            Screen::CopyReady { part, there, was_other } => {
                let Some(over) = self.target(*part, *there, *was_other) else { return Change::Stay.into() };
                self.copied = Copied::over(Some(over));
                match part {
                    Part::Number => Screen::Copying,
                    Part::Memory => Screen::Filling { done: 0, total: self.memory() as u32, is: Filling::Going },
                }
            }
            Screen::Stopped { done, total } => {
                // It goes on with the same one, also when it was the first that answered.
                self.copied.over = self.copied.over.or(self.copied.had);
                Screen::Filling { done: *done, total: *total, is: Filling::Going }
            }
            Screen::Ended { part, .. } => Self::copy_ready(*part),
            Screen::Data { line, .. } => {
                let Some(screen) = self.keyboard(Typed::Line(*line)) else { return Change::Stay.into() };
                screen
            }
            Screen::Broken { why: Why::File(error), .. } => Screen::Fault { error: *error, scroll: Scroll::default() },
            _ => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    /// Saves the new key under this name.
    fn name(&mut self, name: &str, by: By) -> Step {
        self.screen = match path_of(name) {
            Some(path) => Self::keeping(Keep::New { path, by }),
            None => Screen::NotSaved { why: ProblemCode::TooLong, keep: None },
        };
        Change::Opened.into()
    }

    /// What Down opens on a screen that says something.
    fn open_more(&mut self) -> Step {
        self.screen = match &self.screen {
            Screen::Read { .. } => Screen::Kinds { selected: 0 },
            Screen::Unsure { .. } => Screen::Found { selected: 0 },
            Screen::Ready | Screen::Using { .. } => self.details(false),
            _ => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    fn do_type(&mut self, touch: Touch, is_ok: bool, around: &Around<'_, '_, Options>) -> Step {
        let (turn, language) = (around.settings().turn, around.settings().language);
        let (Screen::Naming { keyboard } | Screen::Bytes { keyboard, .. }) = &mut self.screen else {
            return Change::Stay.into();
        };
        let before = Line::of(keyboard.text());
        match keyboard.touch(touch, is_ok, turn, around.now) {
            Typing::Going => {
                let is_another = keyboard.text() != before.as_str();
                if let Screen::Bytes { is_meant, .. } = &mut self.screen {
                    *is_meant &= !is_another;
                }
                return Change::Moved.into();
            }
            Typing::Left => return self.back(language),
            Typing::Saved => {}
        }
        let text = Line::of(keyboard.text());
        let Screen::Bytes { of, is_meant, .. } = self.screen else { return self.name(text.as_str(), By::Keyboard) };
        let Some(bytes) = bytes_of(text.as_str()) else { return Change::Stay.into() };
        let kind = match of {
            Typed::New(kind) => Some(kind.protocol()),
            Typed::Number => self.key().map(|key| key.protocol()),
            Typed::Line(_) => None,
        };
        if !is_meant && kind.is_some_and(|kind| make(kind, bytes.bytes(), false).is_none()) {
            return self.warn(text.as_str());
        }
        let (edit, line) = match of {
            Typed::New(kind) => {
                let Some(key) = make(kind.protocol(), bytes.bytes(), true) else { return Change::Stay.into() };
                (self.subject, self.place, self.is_kept) = (Some(Subject::New(New::Bare(key))), (1, 1), None);
                self.screen = Screen::Found { selected: 0 };
                return Change::Opened.into();
            }
            Typed::Number => (Edit::Number { bytes, as_typed: true }, None),
            Typed::Line(line) => (Edit::Memory { at: line as u32, piece: bytes }, Some(line)),
        };
        self.screen = Self::keeping(Keep::Edit { edit, line });
        Change::Opened.into()
    }

    /// The number is wrong for its kind. OK is still on what saves it, and does so when it is meant.
    fn warn(&mut self, text: &str) -> Step {
        let Screen::Bytes { keyboard, is_meant, .. } = &mut self.screen else { return Change::Stay.into() };
        keyboard.offer(text);
        *is_meant = true;
        Change::Corrected.into()
    }

    /// The arrows, in what is on the screen.
    fn move_to(&mut self, touch: Touch, around: &Around<'_, '_, Options>) -> Step {
        let (rows, memory) = (self.rows(), self.memory());
        match &mut self.screen {
            Screen::Kinds { selected }
            | Screen::Search { selected, .. }
            | Screen::Types { selected, .. }
            | Screen::Found { selected }
            | Screen::Menu { selected }
            | Screen::Names { selected, .. } => *selected = leap(*selected, rows, touch),
            Screen::Details { scroll, .. } | Screen::Fault { scroll, .. } => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            Screen::Data { line, from, .. } => {
                let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Change::Stay.into() };
                // The page has half as many in a line when there is little room.
                let across = if around.settings().turn == Turn::Portrait { LINE / 2 } else { LINE };
                let to = match key {
                    Button::Up => line.saturating_sub(across),
                    Button::Down => *line + across,
                    Button::Left => line.saturating_sub(PAGE),
                    Button::Right => *line + PAGE,
                    Button::Ok | Button::Back => return Change::Stay.into(),
                };
                (*line, *from) = (to.min(memory.saturating_sub(LINE)), None);
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    /// How many there are in the list that is on.
    fn rows(&self) -> usize {
        match self.screen {
            Screen::Kinds { .. } => 2,
            // The last one looks again.
            Screen::Search { going, .. } => {
                self.devices.count() + usize::from(going.is_none() && self.devices.count() > 0)
            }
            Screen::Types { .. } => Kind::ALL.len(),
            Screen::Found { .. } => 3,
            Screen::Menu { .. } => self.menu().count(),
            Screen::Names { .. } => NAMES + 1,
            _ => 0,
        }
    }

    /// To where the person came from.
    fn back(&mut self, language: Language) -> Step {
        // What a program opened has nothing under it.
        if self.asked.is_some() {
            return Step::Leave;
        }
        self.screen = match &self.screen {
            Screen::Kinds { .. } => Self::read(Which::Any),
            Screen::Search { .. } if self.began != Began::Pins => {
                // The one that was open from the list would come back from what is under this, and lead here again.
                (self.subject, self.is_from_list) = (None, false);
                Screen::Kinds { selected: 1 }
            }
            // The key that was there before is still good.
            Screen::Read { .. } if self.subject.is_some() => Screen::Found { selected: 0 },
            Screen::Read { .. } | Screen::Unsure { .. } | Screen::Found { .. } if self.is_from_list => {
                Screen::Search { selected: self.devices.chosen(self.key()), going: None }
            }
            Screen::Found { .. } if self.began == Began::Add => match self.key() {
                Some(key) => Self::types(Kind::of(key.protocol())),
                None => return Step::Leave,
            },
            Screen::Menu { .. } if self.path().is_some() => self.details(false),
            Screen::Menu { .. } => Screen::Found { selected: 2 },
            Screen::Names { .. } | Screen::NotSaved { keep: None, .. } => Screen::Found { selected: 0 },
            Screen::Naming { .. } => Screen::Names { selected: NAMES, numbers: None, language },
            Screen::Keeping { keep, .. } | Screen::NotSaved { keep: Some(keep), .. } => match keep {
                Keep::New { .. } => Self::names(language),
                Keep::Edit { line: Some(line), .. } => Self::data(*line),
                Keep::Edit { line: None, .. } => self.menu_on(Does::Number),
            },
            Screen::Saved { is_new: false } => self.menu_on(Does::Number),
            Screen::Using { is_all: false, .. } | Screen::CutOff { is_all: false, .. } => self.base(),
            Screen::Details { is_from_menu: true, .. } => self.menu_on(Does::Details),
            Screen::Details { .. } => self.base(),
            Screen::Copying => self.menu_on(Does::Copy),
            Screen::Filling { .. } | Screen::Stopped { .. } => self.menu_on(Does::CopyMemory),
            Screen::CopyReady { part: Part::Number, .. } | Screen::Ended { part: Part::Number, .. } => {
                self.menu_on(Does::Copy)
            }
            Screen::CopyReady { .. } | Screen::Ended { .. } => self.menu_on(Does::CopyMemory),
            Screen::Data { .. } => self.menu_on(Does::Memory),
            Screen::Bytes { of: Typed::New(kind), .. } => Self::types(*kind),
            Screen::Bytes { of: Typed::Number, .. } => self.menu_on(Does::Number),
            Screen::Bytes { of: Typed::Line(line), .. } => Self::data(*line),
            Screen::Broken { is_still_there: true, .. } => Screen::Menu { selected: 0 },
            Screen::Fault { error, .. } => Screen::Broken { why: Why::File(*error), is_still_there: false },
            Screen::Read { .. }
            | Screen::Unsure { .. }
            | Screen::Search { .. }
            | Screen::Types { .. }
            | Screen::Found { .. }
            | Screen::Saved { .. }
            | Screen::Opening { .. }
            | Screen::Linked
            | Screen::Ready
            | Screen::Using { .. }
            | Screen::CutOff { .. }
            | Screen::Broken { .. } => return Step::Leave,
        };
        Change::Returned.into()
    }

    /// The card is in the way. What reads begins again once it is not, and what writes waits for a key.
    fn card_trouble(&self, code: ProblemCode) -> Option<Step> {
        let trouble = CardTrouble::of(code)?;
        Some(Step::Card(match &self.subject {
            Some(subject) => trouble.titled(Title::Theirs(subject.title())),
            None => trouble,
        }))
    }

    fn fail(&mut self, code: ProblemCode) -> Step {
        if let Some(step) = self.card_trouble(code) {
            return step;
        }
        let why = self.fault.take().map_or(Why::Code(code), Why::File);
        // What was read is still here, whatever the card has.
        let is_still_there = matches!(self.subject, Some(Subject::New(_)));
        self.screen = Screen::Broken { why, is_still_there };
        Change::Opened.into()
    }

    /// The name is taken, so the person gets one that is free, and still has to say yes to it.
    fn offer(&mut self, path: &Line, by: By, free: &Line, language: Language) -> Step {
        let name = |path: &Line| Subject::saved(path.clone()).title();
        let keyboard = Keyboard::new(Alphabet::File, LONGEST).with_text(name(path).as_str());
        self.screen = match keyboard.filter(|_| by == By::Keyboard) {
            Some(mut keyboard) => {
                keyboard.offer(name(free).as_str());
                Screen::Naming { keyboard }
            }
            None => Self::names(language),
        };
        Change::Corrected.into()
    }

    /// To write to the card is over.
    fn kept(&mut self, ending: Ending, language: Language) -> Step {
        let Screen::Keeping { keep, taken, made } = mem::replace(&mut self.screen, Screen::Saved { is_new: true })
        else {
            return Change::Stay.into();
        };
        match (ending, keep, taken) {
            (Ending::Done, Keep::New { path, .. }, taken) => {
                if let Some((key, revision)) = made {
                    self.subject = Some(Subject::Saved { path: taken.unwrap_or(path), key: Some(key), revision });
                }
            }
            (Ending::Done, Keep::Edit { line, .. }, _) => {
                match (&mut self.subject, made) {
                    (Some(Subject::Saved { key, revision, .. }), Some(made)) => {
                        (*key, *revision) = (Some(made.0), made.1)
                    }
                    // Its memory is now where that of a key that was read is.
                    (Some(Subject::New(new)), _) => *new = New::Read(new.key()),
                    _ => {}
                }
                self.screen = line.map_or(Screen::Saved { is_new: false }, Self::data);
            }
            (Ending::Failed(ProblemCode::Exists), Keep::New { path, by }, Some(free))
                if !matches!(by, By::Program { .. }) =>
            {
                return self.offer(&path, by, &free, language);
            }
            (ending, keep, _) => {
                let why = if let Ending::Failed(code) = ending { code } else { ProblemCode::Stopped };
                self.screen = Screen::NotSaved { why, keep: Some(keep) };
                if let Some(step) = self.card_trouble(why) {
                    return step;
                }
            }
        }
        Change::Opened.into()
    }

    /// A copy is over.
    fn copied(&mut self, part: Part, ending: Ending, language: Language) -> Step {
        self.screen = match (self.copied.end, ending) {
            (Some(end @ (End::Other | End::OtherKind)), _) => {
                Screen::CopyReady { part, there: None, was_other: end == End::Other }
            }
            (Some(end), _) => Screen::Ended { part, end },
            (None, Ending::Failed(code)) => return self.fail(code),
            (None, _) => return self.back(language),
        };
        Change::Opened.into()
    }

    fn hear(&mut self, found: Found) -> Step {
        let change = match (&mut self.screen, found) {
            (Screen::Read { seen, .. }, Found::Seen(now)) => {
                *seen = now;
                Change::Progress
            }
            (Screen::Read { .. }, Found::Key { key, at, of }) => {
                (self.subject, self.place, self.is_kept) = (Some(Subject::New(New::Read(key))), (at, of), None);
                if self.began == Began::Draft {
                    self.began = Began::Read;
                }
                self.id = id_of(&key);
                Change::Stay
            }
            (Screen::Read { .. }, Found::Wrong(rom)) => {
                let key = number_only(rom);
                (self.subject, self.place, self.is_kept) = (Some(Subject::New(New::Bare(key))), (1, 1), None);
                self.id = id_of(&key);
                Change::Stay
            }
            (_, Found::Kept(is_kept)) => {
                self.is_kept = Some(is_kept);
                Change::Stay
            }
            (Screen::CopyReady { there, .. }, Found::There(now)) => {
                *there = now;
                Change::Corrected
            }
            (Screen::Search { .. }, Found::Device { rom, is_there }) => {
                let had = self.devices.count();
                self.devices.see(rom, is_there);
                match self.devices.count() {
                    now if now == had => Change::Progress,
                    // Now OK has something to open.
                    1 => Change::Corrected,
                    _ => Change::Heard(Signal::Done),
                }
            }
            // What is about to change is not what the person has in their hand.
            (Screen::Keeping { .. }, Found::Opened { .. }) => Change::Stay,
            (_, Found::Opened { key, revision }) => {
                if let Some(Subject::Saved { key: known, revision: last, .. }) = &mut self.subject {
                    (*known, *last) = (Some(key), revision);
                }
                Change::Stay
            }
            (_, Found::Broken(error)) => {
                self.fault = Some(error);
                Change::Stay
            }
            (Screen::Data { window, .. }, Found::Bytes { from, bytes }) => {
                *window = Some(Window { from: from as usize, bytes });
                Change::Moved
            }
            (Screen::Names { numbers, .. }, Found::Names(now)) => {
                *numbers = Some(now);
                Change::Corrected
            }
            (Screen::Keeping { taken, .. }, Found::Taken(free)) => {
                *taken = Some(free);
                Change::Stay
            }
            (Screen::Keeping { made, .. }, Found::Saved { key, revision }) => {
                *made = Some((key, revision));
                Change::Stay
            }
            (Screen::Using { .. }, Found::Asked { times, is_crowded }) => {
                let was = (mem::replace(&mut self.served, times), mem::replace(&mut self.is_crowded, is_crowded));
                match (was, is_crowded) {
                    ((_, false), true) | ((0, _), false) => Change::Heard(Signal::Attention),
                    ((_, true), false) => Change::Progress,
                    _ => Change::Stay,
                }
            }
            (Screen::Filling { is, .. }, Found::Away { is_other }) => {
                *is = if is_other { Filling::Other } else { Filling::Away };
                Change::Progress
            }
            (_, Found::Had(rom)) => {
                self.copied.had = Some(rom);
                Change::Stay
            }
            (_, Found::Ended(end)) => {
                self.copied.end = Some(end);
                Change::Stay
            }
            _ => Change::Stay,
        };
        change.into()
    }
}

impl Area for Ibutton {
    const CARD: Card = Card {
        name: "ibutton",
        title: w::KEYS,
        icon: Icon::Key,
        is_in_menu: true,
        entries: &[
            Entry { name: "read", words: w::READ_A_KEY },
            Entry { name: "add", words: w::NEW_KEY },
            Entry { name: "pins", words: w::ON_THE_PINS },
        ],
        files: &[subject::END],
        operations: &[
            Operation::TagRead,
            Operation::TagFacts,
            Operation::TagSave,
            Operation::TagEdit,
            Operation::TagContents,
            Operation::TagUse,
            Operation::TagCopy,
            Operation::IbuttonKinds,
            Operation::IbuttonSearch,
        ],
        guests: &[],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    /// What a key keeps is too large for one room for each area: see [`Shelf`].
    type Held = ();

    fn open(to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<Self> {
        Some(match to {
            To::Screen(At { entry: "" | "read", about: "", .. }) => Self::new(Began::Read, Self::read(Which::Any)),
            To::Screen(At { entry: "add", .. }) => Self::new(Began::Add, Self::types(around.options.kind)),
            To::Screen(At { entry: "pins", .. }) => {
                Self::new(Began::Pins, Screen::Search { selected: 0, going: Some(None) })
            }
            // Only a program goes there, so it is in no list.
            To::Screen(At { entry: "linked", .. }) => Self::new(Began::File, Screen::Linked),
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) => Self::opening(Line::whole(path)?),
            To::Use(path) => {
                let seconds = around.settings().files.closes_after.get().unsigned_abs();
                Self::saved(Line::whole(path)?, Screen::Using { seconds, is_all: true })
            }
            To::Screen(_) | To::Errand(_) => return None,
        })
    }

    fn nature(&self) -> Nature {
        let says = match &self.screen {
            Screen::Read { .. }
            | Screen::Search { going: Some(_), .. }
            | Screen::Keeping { .. }
            | Screen::Copying
            | Screen::Filling { .. } => Says::Signal(Signal::Working),
            Screen::Using { .. } => Says::Signal(Signal::Sending),
            Screen::Found { .. } if matches!(self.began, Began::Add | Began::Draft) => Says::Nothing,
            Screen::Found { .. }
            | Screen::Saved { .. }
            | Screen::Ended { end: End::Copied(_) | End::MemoryCopied, .. } => Says::Signal(Signal::Done),
            Screen::Ended { end: End::NoChange | End::Same, .. } | Screen::CopyReady { was_other: true, .. } => {
                Says::Signal(Signal::Attention)
            }
            Screen::Unsure { .. }
            | Screen::NotSaved { .. }
            | Screen::CutOff { .. }
            | Screen::Broken { .. }
            | Screen::Ended { .. } => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match self.screen {
            Screen::Saved { .. } => Some(oxiflipper_ui::End::Screen(1000)),
            Screen::Ready | Screen::Found { .. } if self.asked == Some(Operation::TagUse) => {
                Some(oxiflipper_ui::End::Screen(1000))
            }
            Screen::CopyReady { was_other: true, .. } => Some(oxiflipper_ui::End::Screen(2000)),
            _ => None,
        };
        let is_awaited = matches!(self.screen, Screen::Copying | Screen::Filling { .. } | Screen::Keeping { .. });
        Nature { says, end, is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        self.show_screen(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Button::Back);
        if !is_back {
            self.asked = None;
        }
        match (&self.screen, touch) {
            (Screen::Naming { .. } | Screen::Bytes { .. }, _) => self.do_type(touch, is_ok, around),
            _ if is_back => self.back(around.settings().language),
            _ if is_ok => self.do_ok(around),
            (
                Screen::Read { .. } | Screen::Unsure { .. } | Screen::Ready | Screen::Using { .. },
                Touch::Press(Button::Down),
            ) => self.open_more(),
            // What came up with a key goes with it.
            (_, Touch::Press(_) | Touch::Repeat(_)) => self.move_to(touch, around),
            _ => Change::Stay.into(),
        }
    }

    fn end(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::CopyReady { was_other, .. } => {
                *was_other = false;
                Change::Corrected.into()
            }
            Screen::Saved { .. } | Screen::Ready | Screen::Found { .. } => self.back(around.settings().language),
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            // What was found stays.
            Screen::Search { going: going @ Some(_), .. } => {
                *going = None;
                Change::Returned.into()
            }
            Screen::Filling { done, total, .. } => {
                self.screen = Screen::Stopped { done: *done, total: *total };
                Change::Opened.into()
            }
            _ => self.back(around.settings().language),
        }
    }

    fn work(&self) -> Option<Work> {
        Some(match &self.screen {
            Screen::Read { which, .. } => Work::Read(*which),
            Screen::Search { going, .. } => Work::Search { seconds: (*going)? },
            Screen::Unsure { .. } | Screen::Found { .. } => match self.subject.as_ref()? {
                Subject::New(new) if self.is_kept.is_none() && self.is_ours() => Work::Keep(*new),
                _ => return None,
            },
            Screen::Types { is_asked: true, .. } => Work::Kinds,
            Screen::Names { numbers: None, language, .. } => {
                Work::Names { language: *language, kind: self.key()?.protocol() }
            }
            Screen::Keeping { keep, .. } => match (keep, self.subject.as_ref()?) {
                (Keep::New { path, by }, subject) => {
                    let is_numbered = *by == By::Program { is_numbered: true };
                    Work::Save { what: subject.what(), path: path.clone(), is_numbered }
                }
                (Keep::Edit { edit, .. }, Subject::Saved { path, revision, .. }) => {
                    Work::Edit { path: path.clone(), revision: *revision, edit: *edit }
                }
                (Keep::Edit { edit: Edit::Memory { at, piece }, .. }, Subject::New(new)) => {
                    Work::Put { new: *new, at: *at, piece: *piece }
                }
                (Keep::Edit { edit: Edit::Number { .. }, .. }, Subject::New(_)) => return None,
            },
            Screen::Opening { .. } => Work::Open { path: self.subject.as_ref()?.file()?.clone() },
            Screen::Using { seconds, .. } => Work::Use { what: self.what()?, seconds: *seconds },
            Screen::CopyReady { .. } => Work::Look,
            Screen::Copying => Work::Copy { what: self.what()?, over: self.copied.over },
            Screen::Filling { .. } => Work::CopyMemory { what: self.what()?, over: self.copied.over },
            Screen::Data { line, window, from } => {
                let from = self.wanted(*line, *from);
                if window.as_ref().is_some_and(|window| window.from == from) {
                    return None;
                }
                Work::Peek { what: self.what()?, from: from as u32 }
            }
            _ => return None,
        })
    }

    fn begins(&mut self, work: &Work) {
        self.fault = None;
        match (work, &mut self.screen) {
            (Work::Read(_), Screen::Read { seen, .. }) => *seen = Seen::Nothing,
            (Work::Search { .. }, _) => self.devices.nobody_is_there(),
            (Work::Copy { over, .. } | Work::CopyMemory { over, .. }, _) => self.copied = Copied::over(*over),
            (Work::Use { .. }, _) => (self.served, self.is_crowded) = (0, false),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        let language = around.settings().language;
        let ending = match told {
            Told::Found(found) => return self.hear(found),
            Told::Progress { done: now, total: all } => {
                if let Screen::Filling { done, total, is } = &mut self.screen {
                    (*done, *total, *is) = (now, all, Filling::Going);
                    (self.copied.written, self.copied.total) = (now, all);
                }
                return Change::Progress.into();
            }
            Told::Over(ending) => ending,
        };
        self.screen = match (work, ending) {
            (Work::Save { .. } | Work::Edit { .. } | Work::Put { .. }, _) => return self.kept(ending, language),
            (Work::Copy { .. }, _) => return self.copied(Part::Number, ending, language),
            (Work::CopyMemory { .. }, _) => return self.copied(Part::Memory, ending, language),
            (Work::Read(_), Ending::Done) => match self.key() {
                Some(Key::Dallas(key)) if !key.rom.is_right() => Screen::Unsure { rom: key.rom },
                _ => Screen::Found { selected: 0 },
            },
            (Work::Open { .. }, Ending::Done) => match self.screen {
                Screen::Opening { then: Then::Details } => self.details(false),
                Screen::Opening { then: Then::Found } => Screen::Found { selected: 0 },
                _ => Screen::Ready,
            },
            // Whoever asked wants to know what came of it, so it is still there for a moment.
            (Work::Use { .. }, Ending::Done) if self.asked.is_some() => self.base(),
            (Work::Names { .. }, Ending::Failed(why)) => match self.card_trouble(why) {
                Some(step) => return step,
                None => Screen::NotSaved { why, keep: None },
            },
            (Work::Use { .. }, Ending::Failed(ProblemCode::Failed)) => match self.screen {
                Screen::Using { seconds, is_all } => Screen::CutOff { seconds, is_all },
                _ => return Change::Stay.into(),
            },
            (Work::Open { .. } | Work::Use { .. } | Work::Peek { .. }, Ending::Failed(code)) => {
                return self.fail(code);
            }
            (Work::Keep(_), _) => {
                self.is_kept.get_or_insert(false);
                return Change::Stay.into();
            }
            (Work::Kinds, _) => {
                if let Screen::Types { is_asked, .. } = &mut self.screen {
                    *is_asked = false;
                }
                return Change::Stay.into();
            }
            // Whatever still wants it is stopped there.
            _ => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        match with {
            Returned::Answer(Answer::Path(now)) => {
                if let Some(Subject::Saved { path, .. }) = &mut self.subject {
                    *path = now.clone();
                }
            }
            Returned::Answer(Answer::Trashed(_) | Answer::Deleted) => return Step::Leave,
            Returned::Left | Returned::Answer(_) => {}
            Returned::NotOpened(code) => {
                self.screen = Screen::Broken { why: Why::Code(code), is_still_there: true };
                return Change::Opened.into();
            }
        }
        Change::Returned.into()
    }

    fn fold(&self) -> Option<Spot> {
        let is_whole = matches!(
            self.screen,
            Screen::Opening { .. }
                | Screen::Unsure { .. }
                | Screen::Found { .. }
                | Screen::Names { .. }
                | Screen::Ready
                | Screen::Details { .. }
                | Screen::Menu { .. }
                | Screen::Data { .. }
                | Screen::Broken { .. }
                | Screen::Saved { .. }
                | Screen::CopyReady { .. }
                | Screen::Ended { .. }
        );
        let file = match &self.subject {
            Some(Subject::New(_)) if self.is_kept == Some(true) => Some(Line::of(DRAFT)),
            subject => subject.as_ref().and_then(Subject::file).cloned(),
        };
        file.filter(|_| is_whole).map(|path| Spot::new("ibutton").about(path))
    }

    /// Without a card a key that was read is nowhere else, and what somebody types never is.
    fn is_unsaved(&self) -> bool {
        let is_typing = matches!(self.screen, Screen::Naming { .. } | Screen::Bytes { .. });
        match self.subject {
            Some(Subject::New(_)) if self.is_kept == Some(true) => is_typing,
            Some(Subject::New(New::Bare(_))) if self.is_ours() => true,
            Some(Subject::New(New::Read(_))) => true,
            _ => is_typing,
        }
    }

    fn ask(request: &Request<'_>, _: &mut Around<'_, '_, Options>) -> Result<Self, ProblemCode> {
        Self::asked(request)
    }

    fn found(&self) -> JobFound<'_> {
        self.gives()
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::give(give);
    }
}
