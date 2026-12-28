// SPDX-License-Identifier: GPL-3.0-only

//! What the mods are for. A group is a folder of `apps`, so what a person arranges on a computer is what shows here. Two
//! folders of Momentum that are the same thing for a person are one group.

use oxiflipper_design::{Icon, Line, Text};
use oxiflipper_ports::mods as port;
use oxiflipper_ui::{Both, Stays};

use crate::words::{ALL, OPEN_WITH};

pub(crate) type Folder = Text<32>;

struct Known {
    words: Both,
    icon: Icon,
    /// The first one is the name of the group for whoever opens it from elsewhere.
    folders: &'static [&'static str],
}

const KNOWN: [Known; 10] = [
    Known { words: Both("Games", "Jogos"), icon: Icon::Game, folders: &["Games"] },
    Known { words: Both("Cards", "Cartões"), icon: Icon::Card, folders: &["NFC", "RFID"] },
    Known { words: Both("Keys", "Chaves"), icon: Icon::Key, folders: &["iButton"] },
    Known { words: Both("Signals", "Sinais"), icon: Icon::Radio, folders: &["Sub-GHz"] },
    Known { words: Both("Remotes", "Controles"), icon: Icon::Remote, folders: &["Infrared"] },
    Known { words: Both("Pins", "Pinos"), icon: Icon::Pins, folders: &["GPIO"] },
    Known { words: Both("Bluetooth", "Bluetooth"), icon: Icon::Bluetooth, folders: &["Bluetooth"] },
    Known { words: Both("Computer", "PC"), icon: Icon::Usb, folders: &["USB"] },
    Known { words: Both("Sound", "Som"), icon: Icon::Sound, folders: &["Media"] },
    Known { words: Both("Tools", "Utilitários"), icon: Icon::Tools, folders: &["Tools"] },
];

/// Which mods a list has.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum Among {
    #[default]
    All,
    /// One of the groups that we know, by its place.
    Known(usize),
    /// A folder that the person made.
    Folder(Folder),
    /// Those with this in their name, or in what they are for.
    With(Text<64>),
    /// Those that open this file.
    For(Line),
}

/// What a list is called: our words, or what somebody typed or gave to a folder.
pub(crate) enum Called<'a> {
    Ours(Both),
    Theirs(&'a str),
}

impl Among {
    pub(crate) fn games() -> Self {
        Self::Known(0)
    }

    /// The group that this folder belongs to.
    fn of(folder: &str) -> Option<Self> {
        let is_it = |known: &Known| known.folders.iter().any(|other| other.eq_ignore_ascii_case(folder));
        KNOWN.iter().position(is_it).map(Self::Known).or_else(|| Text::whole(folder).map(Self::Folder))
    }

    /// How a place names it: nothing for all of them, a folder, `?` and what is looked for, or the path of a file.
    pub(crate) fn read(about: &str) -> Option<Self> {
        match about.strip_prefix('?') {
            _ if about.is_empty() => Some(Self::All),
            Some(word) => Text::whole(word).map(Self::With),
            None if about.starts_with('/') => Line::whole(about).map(Self::For),
            None => Self::of(about),
        }
    }

    /// See [`Self::read`].
    pub(crate) fn write(&self, to: &mut dyn FnMut(&str)) {
        match self {
            Self::All => {}
            Self::Known(at) => to(KNOWN[*at].folders[0]),
            Self::Folder(name) => to(name.as_str()),
            Self::With(word) => {
                to("?");
                to(word.as_str());
            }
            Self::For(path) => to(path.as_str()),
        }
    }

    pub(crate) fn called(&self) -> Called<'_> {
        match self {
            Self::All => Called::Ours(ALL),
            Self::Known(at) => Called::Ours(KNOWN[*at].words),
            Self::Folder(name) => Called::Theirs(name.as_str()),
            Self::With(word) => Called::Theirs(word.as_str()),
            Self::For(_) => Called::Ours(OPEN_WITH),
        }
    }

    /// The same for whoever has the mods. `folder` is room for the name of one.
    pub(crate) fn port<'a>(&'a self, folder: &'a mut [&'a str; 1]) -> port::Among<'a> {
        match self {
            Self::All => port::Among::All,
            Self::Known(at) => port::Among::Folders(KNOWN[*at].folders),
            Self::Folder(name) => {
                folder[0] = name.as_str();
                port::Among::Folders(folder)
            }
            Self::With(word) => port::Among::With(word.as_str()),
            Self::For(path) => port::Among::Opening(path.as_str()),
        }
    }
}

/// The groups that have a mod.
#[derive(Stays)]
pub(crate) struct Groups {
    known: [bool; KNOWN.len()],
    /// Those that the person made, by name.
    folders: [Folder; Self::MOST],
    count: usize,
    pub is_cut: bool,
    /// How many mods there are. None until all of this is known.
    pub mods: Option<u16>,
}

impl Default for Groups {
    fn default() -> Self {
        let folders = [const { Folder::EMPTY }; Self::MOST];
        Self { known: [false; KNOWN.len()], folders, count: 0, is_cut: false, mods: None }
    }
}

impl Groups {
    const MOST: usize = 10;

    pub fn push(&mut self, folder: &str) {
        match Among::of(folder) {
            Some(Among::Known(at)) => self.known[at] = true,
            Some(Among::Folder(folder)) if self.count < Self::MOST => {
                let is_after = |other: &Folder| other.as_str().to_lowercase_cmp(folder.as_str()).is_gt();
                let at = self.folders[..self.count].iter().position(is_after).unwrap_or(self.count);
                self.folders[at..=self.count].rotate_right(1);
                self.folders[at] = folder;
                self.count += 1;
            }
            _ => self.is_cut = true,
        }
    }

    /// Without the one with all of them, which is always the first.
    pub fn all(&self) -> impl Iterator<Item = (Among, Icon)> + '_ {
        let known = (0..KNOWN.len()).filter(|at| self.known[*at]).map(|at| (Among::Known(at), KNOWN[at].icon));
        let folders = self.folders[..self.count].iter().map(|name| (Among::Folder(name.clone()), Icon::Folder));
        known.chain(folders)
    }
}

trait Compare {
    fn to_lowercase_cmp(&self, other: &str) -> core::cmp::Ordering;
}

impl Compare for str {
    fn to_lowercase_cmp(&self, other: &str) -> core::cmp::Ordering {
        self.chars().flat_map(char::to_lowercase).cmp(other.chars().flat_map(char::to_lowercase))
    }
}
