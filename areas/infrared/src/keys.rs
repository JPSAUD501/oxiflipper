// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ui::Stays;
use oxiflipper_design::Line;
use oxiflipper_files::Place;
use oxiflipper_infrared::Message;
use oxiflipper_ui::Language;

use crate::{Button, Kind, What};

/// How many keys of one remote there is room for, and how many bytes for all their names.
const MOST: usize = 100;
const NAMES: usize = 1000;
/// How many keys can be learned beside those that were asked for.
const EXTRA: usize = 16;

/// What the keys of a remote are called, and where each one is in the file. The signals stay on the card.
#[derive(Stays)]
pub struct Saved {
    path: Line,
    names: [u8; NAMES],
    /// Where the name of each key ends, and the place of its signal.
    keys: [Option<(u16, Place)>; MOST],
    count: usize,
    /// It has more keys than there is room for.
    is_cut: bool,
}

impl Saved {
    pub fn new(path: Line) -> Self {
        Self { path, names: [0; NAMES], keys: [None; MOST], count: 0, is_cut: false }
    }

    pub fn path(&self) -> &Line {
        &self.path
    }

    /// Of the file, without its folder and its type.
    pub fn title(&self) -> &str {
        let name = self.path.as_str().rsplit('/').next().unwrap_or_default();
        name.rsplit_once('.').map_or(name, |(name, _)| name)
    }

    pub fn push(&mut self, name: &str, place: Place) {
        let start = self.end(self.count);
        let end = start + name.len();
        // One that comes after others that had no room would seem to be next to them.
        let is_room = !self.is_cut && self.count < MOST;
        match self.names.get_mut(start..end).filter(|_| is_room) {
            Some(room) => {
                room.copy_from_slice(name.as_bytes());
                self.keys[self.count] = Some((end as u16, place));
                self.count += 1;
            }
            None => self.is_cut = true,
        }
    }

    /// Where the names of the keys before this one end.
    fn end(&self, at: usize) -> usize {
        at.checked_sub(1).and_then(|before| self.keys[before]).map_or(0, |(end, _)| end.into())
    }

    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }

    fn name(&self, at: usize) -> &str {
        str::from_utf8(&self.names[self.end(at)..self.end(at + 1)]).unwrap_or_default()
    }

    fn what(&self, at: usize) -> Option<What> {
        let (_, place) = (*self.keys.get(at)?)?;
        Some(What::Saved { path: self.path.clone(), place })
    }
}

/// What was heard of a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Heard {
    Known(Message),
    /// No protocol knows it. [`Held`](crate::Held) has it at this place, with so many lengths.
    Recorded {
        at: u8,
        lengths: u16,
    },
}

/// The keys that were just learned, and are not in a file yet.
#[derive(Stays)]
pub struct Learned {
    kind: Kind,
    known: [Option<Heard>; Button::ALL.len()],
    more: [Option<Heard>; EXTRA],
}

impl Learned {
    /// How many keys there is room for.
    pub const MOST: usize = Button::ALL.len() + EXTRA;

    pub const fn new(kind: Kind) -> Self {
        Self { kind, known: [None; Button::ALL.len()], more: [None; EXTRA] }
    }

    const fn asked(&self) -> &'static [Button] {
        self.kind.asks_for()
    }

    /// Whether every button that such a remote should have was heard.
    pub fn has_all(&self) -> bool {
        let asked = self.asked().len();
        asked > 0 && self.known[..asked].iter().all(Option::is_some)
    }

    pub fn count(&self) -> usize {
        self.all().count()
    }

    fn all(&self) -> impl Iterator<Item = (Option<Button>, Heard)> {
        let known = self.asked().iter().zip(&self.known).filter_map(|(button, heard)| Some((Some(*button), (*heard)?)));
        known.chain(self.more.iter().flatten().map(|heard| (None, *heard)))
    }

    /// The buttons that were asked for, the others that came, and one more while there is room.
    pub fn rows(&self) -> usize {
        let more = self.more.iter().flatten().count();
        self.asked().len() + more + usize::from(more < EXTRA)
    }

    /// What is on a row of the list. There is no button on those that nobody asked for, and nothing on "one more".
    pub fn row(&self, at: usize) -> (Option<Button>, Option<Heard>) {
        match self.asked().get(at) {
            Some(button) => (Some(*button), self.known[at]),
            None => (None, self.more.get(at - self.asked().len()).copied().flatten()),
        }
    }

    /// Puts it on this row, and says which one waits for the next. None when it was there, as when somebody holds the
    /// button.
    pub fn hear(&mut self, at: usize, heard: Heard) -> Option<usize> {
        if self.all().any(|(_, other)| other == heard) {
            return None;
        }
        let asked = self.asked().len();
        let place = if at < asked { self.known.get_mut(at) } else { self.more.get_mut(at - asked) }?;
        *place = Some(heard);
        Some(self.next())
    }

    /// The first one that is missing.
    pub fn next(&self) -> usize {
        (0..self.rows()).find(|at| self.row(*at).1.is_none()).unwrap_or(0)
    }

    /// What a key that nobody asked for is called: "NEC 08", or "RAW 67", for its 67 lengths, when no protocol knows it.
    /// When another one would be the same, it has its address too, or its place.
    pub fn name(&self, heard: Heard) -> Line {
        let others = || self.more.iter().flatten().filter(|other| **other != heard);
        match heard {
            Heard::Known(message) => {
                let is_like = |other: &Heard| matches!(other, Heard::Known(other) if (other.protocol(), other.command()) == (message.protocol(), message.command()));
                let (protocol, address, command) = (message.protocol().name(), message.address(), message.command());
                match others().any(is_like) {
                    true => Line::from_format(format_args!("{protocol} {address:02X} {command:02X}")),
                    false => Line::from_format(format_args!("{protocol} {command:02X}")),
                }
            }
            Heard::Recorded { at, lengths } => {
                match others().any(|other| matches!(other, Heard::Recorded { lengths: other, .. } if *other == lengths))
                {
                    true => Line::from_format(format_args!("RAW {lengths} #{}", at + 1)),
                    false => Line::from_format(format_args!("RAW {lengths}")),
                }
            }
        }
    }
}

/// The keys of a remote, wherever they are.
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
#[derive(Stays)]
pub enum Keys {
    Saved(Saved),
    Learned(Learned),
}

impl Keys {
    pub fn count(&self) -> usize {
        match self {
            Self::Saved(saved) => saved.count,
            Self::Learned(learned) => learned.count(),
        }
    }

    pub fn what(&self, at: usize) -> Option<What> {
        match self {
            Self::Saved(saved) => saved.what(at),
            Self::Learned(learned) => learned.all().nth(at).map(|(_, heard)| What::Learned(heard)),
        }
    }

    fn button(&self, at: usize) -> Option<Button> {
        match self {
            Self::Saved(saved) => Button::named(saved.name(at)),
            Self::Learned(learned) => learned.all().nth(at).and_then(|(button, _)| button),
        }
    }

    /// The key that does this.
    pub fn find(&self, button: Button) -> Option<usize> {
        (0..self.count()).find(|at| self.button(*at) == Some(button))
    }

    /// What the person reads. Two keys that would have the same words have their names instead.
    pub fn say(&self, at: usize, language: Language) -> Line {
        let is_other = |button| (0..self.count()).any(|other| other != at && self.button(other) == Some(button));
        match (self.button(at).filter(|button| !is_other(*button)), self) {
            (Some(button), _) => Line::of(button.words().of(language)),
            // One without a name is known by its place.
            (None, Self::Saved(saved)) if saved.name(at).is_empty() => Line::from_format(format_args!("#{}", at + 1)),
            (None, Self::Saved(saved)) => Line::of(saved.name(at)),
            (None, Self::Learned(learned)) => {
                learned.all().nth(at).map_or(Line::default(), |(_, heard)| learned.name(heard))
            }
        }
    }
}
