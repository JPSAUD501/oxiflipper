// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{LONGEST, Line, free_name, is_same_name};
use oxiflipper_files::Place;
use oxiflipper_infrared::Message;
use oxiflipper_ui::{Language, Stays};

use crate::{
    Held, What,
    button::{Button, Buttons, Climate, Climates, Kind, Reader},
    words,
    work::{Edit, row},
};

/// How many buttons of one remote there is room for, and how many bytes for all their names.
pub(crate) const MOST: usize = 100;
const NAMES: usize = 1000;

/// What the buttons of a file are called, in its order. The signals stay on the card.
#[derive(Stays)]
pub struct Names {
    names: [u8; NAMES],
    /// Where the name of each one ends, and what else is known of it.
    all: [Option<(u16, Mark)>; MOST],
    count: usize,
    /// There are more than there is room for.
    is_cut: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Mark {
    Signal {
        place: Place,
        state: State,
    },
    /// So many signals of a library have this name.
    Group(u32),
}

/// What a file has for a button.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum State {
    Known,
    /// Only its lengths, because no protocol knew it.
    Raw,
    /// It cannot be sent.
    Broken,
}

impl Default for Names {
    fn default() -> Self {
        Self { names: [0; NAMES], all: [const { None }; MOST], count: 0, is_cut: false }
    }
}

impl Names {
    /// Only this one, of a library where nobody counted it.
    pub fn of_group(name: &str) -> Self {
        let mut names = Self::default();
        names.push(name, Mark::Group(0));
        names
    }

    pub fn push(&mut self, name: &str, mark: Mark) {
        let start = self.end(self.count);
        let end = start + name.len();
        // One that comes after others that had no room would seem to be next to them.
        let is_room = !self.is_cut && self.count < MOST;
        match self.names.get_mut(start..end).filter(|_| is_room) {
            Some(room) => {
                room.copy_from_slice(name.as_bytes());
                self.all[self.count] = Some((end as u16, mark));
                self.count += 1;
            }
            None => self.is_cut = true,
        }
    }

    /// Where the names before this one end.
    fn end(&self, at: usize) -> usize {
        at.checked_sub(1).and_then(|before| self.all[before]).map_or(0, |(end, _)| end.into())
    }

    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    pub fn name(&self, at: usize) -> &str {
        if at < self.count {
            str::from_utf8(&self.names[self.end(at)..self.end(at + 1)]).unwrap_or_default()
        } else {
            ""
        }
    }

    pub fn mark(&self, at: usize) -> Option<Mark> {
        self.all.get(at).copied().flatten().map(|(_, mark)| mark)
    }

    pub fn state(&self, at: usize) -> Option<State> {
        match self.mark(at)? {
            Mark::Signal { state, .. } => Some(state),
            Mark::Group(_) => None,
        }
    }

    /// How many are like this.
    pub fn count_of(&self, state: State) -> usize {
        (0..self.count).filter(|at| self.state(*at) == Some(state)).count()
    }

    pub fn has(&self, name: &str) -> bool {
        (0..self.count).any(|at| is_same_name(self.name(at), name))
    }

    fn buttons(&self) -> Buttons {
        (0..self.count).filter_map(|at| Button::named(self.name(at))).fold(Buttons::default(), Buttons::with)
    }

    pub fn climate(&self, at: usize) -> Option<Climate> {
        Climate::named(self.name(at))
    }

    fn climates(&self) -> Climates {
        let mut all = Climates::default();
        (0..self.count).filter_map(|at| self.climate(at)).for_each(|climate| all.add(climate));
        all
    }
}

/// What was heard of a button.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Heard {
    Known(Message),
    /// No protocol knows it. [`Held`](crate::Held) has it at this place, with so many lengths.
    Recorded {
        at: u8,
        lengths: u16,
    },
}

/// Buttons that were just learned, and are not in a file yet.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Learned {
    kind: Kind,
    purpose: Purpose,
    /// What the remote that they are for has already.
    has: Buttons,
    climates: Climates,
    /// In the order that the kind asks for them.
    known: [Option<Heard>; Button::OF_TV],
    more: [Option<(Heard, Called)>; Learned::EXTRA],
    /// The names that the person typed, each on a line.
    typed: Line,
    /// The highest number that a button without a name has in the remote that they are for.
    numbered: u32,
}

/// What becomes of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Purpose {
    /// A new remote.
    New,
    /// They go to the end of a remote that is saved.
    Add,
    /// One of them takes the place of the signal of this button, and keeps its name.
    Replace(usize),
}

/// The name of a button that nobody asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Called {
    /// What it says: "NEC 08". Only a program has them like this.
    Own,
    /// Nobody said what it is called: "Button 3", in the words of whoever learned it.
    Numbered(u32, Language),
    Button(Button),
    Climate(Climate),
    /// The person typed it. It is on this line.
    Typed(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Slot {
    Asked(usize),
    More(usize),
}

impl Learned {
    /// How many there is room for beside those that were asked for.
    pub const EXTRA: usize = 16;
    /// How many there is room for.
    pub const MOST: usize = Button::OF_TV + Self::EXTRA;

    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            purpose: Purpose::New,
            has: Buttons::default(),
            climates: Climates::default(),
            known: [const { None }; Button::OF_TV],
            more: [const { None }; Self::EXTRA],
            typed: Line::default(),
            numbered: 0,
        }
    }

    /// More buttons for this remote: only what it lacks is asked for.
    pub fn more_for(names: &Names) -> Self {
        let has = names.buttons();
        let numbered = (0..names.count).filter_map(|at| number_of(names.name(at))).map(|(number, _)| number).max();
        Self {
            purpose: Purpose::Add,
            has,
            climates: names.climates(),
            numbered: numbered.unwrap_or(0),
            ..Self::new(Kind::like(has))
        }
    }

    /// Another signal for this button.
    pub fn again(names: &Names, at: usize) -> Self {
        Self { purpose: Purpose::Replace(at), typed: Line::of(names.name(at)), ..Self::new(Kind::Any) }
    }

    pub const fn kind(&self) -> Kind {
        self.kind
    }

    pub const fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// They are for a remote that is saved already.
    pub const fn add(&mut self) {
        self.purpose = Purpose::Add;
    }

    /// The remote that they are for has a button with this name.
    pub fn is_there(&mut self, name: &str) {
        self.has = Button::named(name).map_or(self.has, |button| self.has.with(button));
        Climate::named(name).into_iter().for_each(|climate| self.climates.add(climate));
        self.numbered = number_of(name).map_or(self.numbered, |(number, _)| self.numbered.max(number));
    }

    /// The buttons that are asked for.
    fn asked(&self) -> impl Iterator<Item = (usize, Button)> + Clone {
        self.kind.asks_for().iter().copied().enumerate().filter(|(_, button)| !self.has.has(*button))
    }

    /// Whether all that was asked for was heard.
    pub fn has_all(&self) -> bool {
        self.purpose == Purpose::Add && self.asked().next().is_none()
            || self.asked().next().is_some() && self.asked().all(|(at, _)| self.known[at].is_some())
    }

    pub fn count(&self) -> usize {
        self.all().count()
    }

    pub fn all(&self) -> impl Iterator<Item = (Slot, Heard)> {
        let known = self.asked().filter_map(|(at, _)| Some((Slot::Asked(at), self.known[at]?)));
        let more = self.more.iter().enumerate().filter_map(|(at, more)| Some((Slot::More(at), (*more)?.0)));
        known.chain(more)
    }

    /// What was asked for, what else came, and one more while there is room.
    pub fn rows(&self) -> usize {
        let more = self.more.iter().flatten().count();
        let most = if let Purpose::Replace(_) = self.purpose { 1 } else { Self::EXTRA };
        self.asked().count() + (more + 1).min(most)
    }

    pub fn slot(&self, row: usize) -> Slot {
        let asked = self.asked().count();
        self.asked().nth(row).map_or(Slot::More(row.saturating_sub(asked)), |(at, _)| Slot::Asked(at))
    }

    /// What is on a row of the list.
    pub fn heard(&self, slot: Slot) -> Option<Heard> {
        match slot {
            Slot::Asked(at) => self.known.get(at).copied().flatten(),
            Slot::More(at) => self.more.get(at).copied().flatten().map(|(heard, _)| heard),
        }
    }

    /// The button that a row asks for.
    pub fn asks(&self, slot: Slot) -> Option<Button> {
        match slot {
            Slot::Asked(at) => self.kind.asks_for().get(at).copied(),
            Slot::More(_) => None,
        }
    }

    /// Puts it on this row, in the place of what was there, and says where. None when it was there already, as when
    /// somebody holds the button.
    pub fn hear(&mut self, row: usize, heard: Heard) -> Option<Slot> {
        if self.all().any(|(_, other)| other == heard) {
            return None;
        }
        let slot = self.slot(row);
        match slot {
            Slot::Asked(at) => *self.known.get_mut(at)? = Some(heard),
            Slot::More(at) => {
                let first = if let Purpose::Replace(_) = self.purpose { Called::Typed(0) } else { Called::Own };
                let place = self.more.get_mut(at)?;
                *place = Some((heard, place.map_or(first, |(_, called)| called)));
            }
        }
        Some(slot)
    }

    /// One that was learned before, with the name that it had.
    pub fn take(&mut self, name: &str, heard: Heard) {
        let button = Button::named(name);
        let asked = self.asked().find(|(at, asked)| Some(*asked) == button && self.known[*at].is_none());
        if let Some((at, _)) = asked {
            self.known[at] = Some(heard);
            return;
        }
        let Some(at) = self.more.iter().position(Option::is_none) else { return };
        let called = match (button, Climate::named(name), number_of(name)) {
            (Some(button), ..) => Called::Button(button),
            (None, Some(climate), _) => Called::Climate(climate),
            (None, None, Some((number, language))) => Called::Numbered(number, language),
            (None, None, None) if self.own_name(heard).as_str() == name => Called::Own,
            (None, None, None) => self.typed(name).unwrap_or(Called::Own),
        };
        self.more[at] = Some((heard, Called::Own));
        self.call(at, called);
    }

    /// The first row that waits for something.
    pub fn next(&self) -> usize {
        let is_empty = |row: &usize| self.heard(self.slot(*row)).is_none();
        (0..self.rows()).find(is_empty).unwrap_or(0)
    }

    /// Whether nobody said yet what this one is called.
    pub fn has_no_name(&self, at: usize) -> bool {
        matches!(self.more.get(at), Some(Some((_, Called::Own | Called::Numbered(..)))))
    }

    /// Gives it the first number that no other one has, until somebody says what it is called.
    pub fn number(&mut self, at: usize, language: Language) {
        let is_free = |number: &u32| {
            let name = numbered(*number, language);
            let is_other = |(slot, _)| slot != Slot::More(at) && is_same_name(self.name(slot).as_str(), name.as_str());
            !self.all().any(is_other)
        };
        let number = (self.numbered + 1..).find(is_free).unwrap_or(1);
        self.call(at, Called::Numbered(number, language));
    }

    pub fn call(&mut self, at: usize, called: Called) {
        if let Some((_, own)) = self.more.get_mut(at).and_then(Option::as_mut) {
            *own = called;
        }
        if let Called::Climate(climate) = called {
            self.climates.add(climate);
        }
    }

    /// Gives it the name that a library has for it, or one like it when the remote has that already.
    pub fn suggest(&mut self, at: usize, name: &str) {
        let called = match (Button::named(name), Climate::named(name)) {
            (Some(button), _) if !self.has_button(button) => Some(Called::Button(button)),
            (None, Some(climate)) if !self.climates.has(climate) => Some(Called::Climate(climate)),
            _ => self.free(name, at).and_then(|free| self.typed(free.as_str())),
        };
        called.into_iter().for_each(|called| self.call(at, called));
    }

    /// Keeps a name that was typed. There may be no room for it.
    pub fn typed(&mut self, name: &str) -> Option<Called> {
        let line = self.typed.as_str().lines().count();
        let is_room = self.typed.as_str().len() + name.len() < 4 * LONGEST;
        is_room.then(|| {
            self.typed = Line::from_format(format_args!("{}{name}\n", self.typed.as_str()));
            Called::Typed(line)
        })
    }

    /// The buttons that a new one may be, because neither the remote nor what was learned has them.
    pub fn free_buttons(&self) -> impl Iterator<Item = Button> + Clone {
        let kind = if self.kind == Kind::Any { Kind::Tv } else { self.kind };
        kind.asks_for().iter().copied().filter(|button| !self.has_button(*button))
    }

    pub fn free_climates(&self) -> impl Iterator<Item = Climate> {
        self.climates.next()
    }

    fn has_button(&self, button: Button) -> bool {
        let is_heard = self.asked().any(|(at, asked)| asked == button && self.known[at].is_some());
        let is_called = self.more.iter().flatten().any(|(_, called)| *called == Called::Button(button));
        self.has.has(button) || is_heard || is_called
    }

    /// The name that a file has for it.
    pub fn name(&self, slot: Slot) -> Line {
        match slot {
            Slot::Asked(at) => Line::of(self.kind.asks_for().get(at).map_or("", |button| button.name())),
            Slot::More(at) => match self.more.get(at).copied().flatten() {
                Some((heard, called)) => self.name_of(heard, called),
                None => Line::of(self.typed.as_str().lines().next().unwrap_or_default()),
            },
        }
    }

    fn name_of(&self, heard: Heard, called: Called) -> Line {
        match called {
            Called::Own => self.own_name(heard),
            Called::Numbered(number, language) => numbered(number, language),
            Called::Button(button) => Line::of(button.name()),
            Called::Climate(climate) => climate.name(),
            Called::Typed(line) => Line::of(self.typed.as_str().lines().nth(line).unwrap_or_default()),
        }
    }

    /// What a program reads of the one that was heard last.
    pub fn row(&self, slot: Slot, heard: Heard) -> Line {
        let (known, raw) = match heard {
            Heard::Known(message) => (Some(message), None),
            Heard::Recorded { lengths, .. } => (None, Some((Held::CARRIER.frequency, lengths.into()))),
        };
        row(self.count(), known, raw, self.name(slot).as_str())
    }

    pub fn say(&self, slot: Slot, reader: Reader) -> Line {
        let name = self.name(slot);
        let words = Button::named(name.as_str()).map(|button| button.say(reader));
        words.or_else(|| Climate::named(name.as_str()).map(|climate| climate.say(reader))).unwrap_or(name)
    }

    /// A name like this that nothing else has. The one that a button has now is free for it.
    pub fn free(&self, wanted: &str, at: usize) -> Option<Line> {
        let is_taken = |name: &str| {
            let is_other = |(slot, _)| slot != Slot::More(at) && is_same_name(self.name(slot).as_str(), name);
            Button::named(name).is_some_and(|button| self.has.has(button)) || self.all().any(is_other)
        };
        if is_taken(wanted) { free_name(wanted, is_taken) } else { Line::whole(wanted) }
    }

    /// What a button that a program heard is called at first: "NEC 08", or "RAW 67", for its 67 lengths, when no
    /// protocol knows it. When another one would be the same, it has its address too, or its place.
    fn own_name(&self, heard: Heard) -> Line {
        let others = || self.more.iter().flatten().map(|(other, _)| *other).filter(|other| *other != heard);
        match heard {
            Heard::Known(message) => {
                let (protocol, address, command) = (message.protocol(), message.address(), message.command());
                let is_like = |other| matches!(other, Heard::Known(other) if (other.protocol(), other.command()) == (protocol, command));
                let protocol = protocol.name();
                match others().any(is_like) {
                    true => Line::from_format(format_args!("{protocol} {address:02X} {command:02X}")),
                    false => Line::from_format(format_args!("{protocol} {command:02X}")),
                }
            }
            Heard::Recorded { at, lengths } => {
                match others().any(|other| matches!(other, Heard::Recorded { lengths: other, .. } if other == lengths))
                {
                    true => Line::from_format(format_args!("RAW {lengths} #{}", at + 1)),
                    false => Line::from_format(format_args!("RAW {lengths}")),
                }
            }
        }
    }
}

/// What a button without a name is called.
fn numbered(number: u32, language: Language) -> Line {
    Line::from_format(format_args!("{} {number}", words::BUTTON.of(language)))
}

fn number_of(name: &str) -> Option<(u32, Language)> {
    let (word, number) = name.rsplit_once(' ')?;
    let language = Language::ALL.iter().copied().find(|language| words::BUTTON.of(*language) == word)?;
    Some((number.parse().ok()?, language))
}

/// The buttons of a remote, wherever they are.
#[derive(Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
pub enum Keys {
    Saved(Names),
    /// Of many devices, so each name is there many times.
    Library(Names),
    Learned(Learned),
    /// Nobody looked which there are. A program wants this changed.
    Asked(Edit),
}

impl Keys {
    pub fn count(&self) -> usize {
        match self {
            Self::Saved(names) | Self::Library(names) => names.count,
            Self::Learned(learned) => learned.count(),
            Self::Asked(_) => 0,
        }
    }

    pub fn names(&self) -> Option<&Names> {
        match self {
            Self::Saved(names) | Self::Library(names) => Some(names),
            Self::Learned(_) | Self::Asked(_) => None,
        }
    }

    pub fn what(&self, at: usize, path: &Line) -> Option<What> {
        match self {
            Self::Saved(names) | Self::Library(names) => match names.mark(at)? {
                Mark::Signal { place, .. } => Some(What::Saved { path: path.clone(), place }),
                Mark::Group(_) => None,
            },
            Self::Learned(learned) => learned.all().nth(at).map(|(_, heard)| What::Learned(heard)),
            Self::Asked(_) => None,
        }
    }

    /// The name that the file has, or will have.
    pub fn name(&self, at: usize) -> Line {
        match self {
            Self::Saved(names) | Self::Library(names) => Line::of(names.name(at)),
            Self::Learned(learned) => learned.all().nth(at).map_or(Line::default(), |(slot, _)| learned.name(slot)),
            Self::Asked(_) => Line::default(),
        }
    }

    pub fn button(&self, at: usize) -> Option<Button> {
        match self {
            Self::Saved(names) | Self::Library(names) => Button::named(names.name(at)),
            Self::Learned(_) | Self::Asked(_) => Button::named(self.name(at).as_str()),
        }
    }

    /// The one that does this.
    pub fn find(&self, button: Button) -> Option<usize> {
        (0..self.count()).find(|at| self.button(*at) == Some(button))
    }

    /// The first of these that is there.
    pub fn first<const COUNT: usize>(&self, pairs: [[Button; 2]; COUNT]) -> Option<[Button; 2]> {
        pairs.into_iter().find(|pair| pair.iter().any(|button| self.find(*button).is_some()))
    }

    /// What the person reads. Two that would have the same words have their names instead.
    pub fn say(&self, at: usize, reader: Reader) -> Line {
        let words = |button: Button| button.words().of(reader.language);
        let button = self.button(at);
        let is_other = |own| (0..self.count()).any(|other| other != at && self.button(other).map(words) == Some(own));
        let name = self.name(at);
        match button.filter(|button| !is_other(words(*button))) {
            Some(own) => own.say(reader),
            // One without a name is known by its place.
            None if name.as_str().is_empty() => Line::from_format(format_args!("#{}", at + 1)),
            None => match Climate::named(name.as_str()) {
                Some(climate) => climate.say(reader),
                None => name,
            },
        }
    }
}
