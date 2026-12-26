// SPDX-License-Identifier: GPL-3.0-only

//! What the other firmware calls things in its files, and what that means here. Read in its
//! `applications/services/loader`, `applications/services/desktop/desktop_keybinds.c` and
//! `applications/main/archive/helpers/archive_favorites.c`.

use oxiflipper_design::{Key, Line, Text};
use oxiflipper_files::Saved;
use oxiflipper_ui::{Arrow, Target};

use crate::{Action, Kind};

/// Its apps, and our places for them.
const APPS: [(&str, &str); 11] = [
    ("Apps", "mods"),
    ("Sub-GHz", "subghz.signals"),
    ("Bad KB", "scripts"),
    ("GPIO", "pins"),
    ("U2F", "login"),
    ("Momentum", "look"),
    ("Settings", "settings"),
    ("NFC", "nfc"),
    ("125 kHz RFID", "rfid"),
    ("iButton", "ibutton"),
    ("Infrared", "infrared"),
];
/// The names of before, in version 0 of the menu and in the older file of the arrows, and one that others use.
const RENAMED: [(&str, &str); 4] =
    [("RFID", "125 kHz RFID"), ("SubGHz", "Sub-GHz"), ("Xtreme", "Momentum"), ("Bad USB", "Bad KB")];
/// What else an arrow does there.
const DOES: [(&str, Action); 7] = [
    ("Lock Menu", Action::Shortcuts),
    ("Lock with PIN", Action::Lock),
    ("Lock Keypad", Action::LockKeys),
    ("Clock", Action::Clock),
    ("Passport", Action::Dolphin),
    ("Device Info", Action::ThisFlipper),
    ("Wipe Device", Action::DeleteAll),
];
const APPS_MENU: &str = "Apps Menu";
const ARCHIVE: &str = "Archive";
/// An arrow that does nothing.
const NOTHING: &str = "_";
/// The one favorite of an app that has a place here.
const TOKEN: &str = "/app:u2f/U2F Token";

pub const MENU_HEADER: &str = "MenuAppList Version ";

fn place(name: &str) -> Option<Target> {
    Text::whole(name).map(Target::Place)
}

/// A path, as whatever it is by its end. Whether it is a folder nobody can tell from it, and it does not matter: the two
/// are the same favorite.
pub fn path(path: &str) -> Option<Target> {
    let path = Line::whole(path)?;
    Some(if Kind::of(path.as_str()).is_some() { Target::Thing(path) } else { Target::File(path) })
}

/// A line of its favorites. One that means nothing here stays, and shows as something that is gone.
pub fn favorite(line: &str) -> Option<Target> {
    match line {
        "" => None,
        TOKEN => place("login"),
        line => path(line),
    }
}

pub fn as_favorite(target: &Target) -> Option<&str> {
    match target {
        Target::Thing(path) | Target::File(path) | Target::Folder(path) => Some(path.as_str()),
        Target::Place(name) if name.as_str() == "login" => Some(TOKEN),
        Target::Place(_) | Target::Action(_) | Target::Mod(_) => None,
    }
}

/// A line of its menu: the name of an app, or the path of one.
pub fn row(line: &str) -> Option<Target> {
    let line = RENAMED.iter().find(|(before, _)| *before == line).map_or(line, |(_, now)| now);
    match APPS.iter().find(|(name, _)| *name == line) {
        Some((_, ours)) => place(ours),
        None if line.starts_with('/') => path(line),
        // An app of the card by its name, which the list of mods may know.
        None => Text::whole(line).filter(|name| !name.as_str().is_empty()).map(Target::Mod),
    }
}

pub fn as_row(target: &Target) -> Option<&str> {
    match target {
        Target::Thing(path) | Target::File(path) => Some(path.as_str()),
        Target::Mod(name) => Some(name.as_str()),
        Target::Place(ours) => APPS.iter().find(|(_, name)| *name == ours.as_str()).map(|(name, _)| *name),
        Target::Folder(_) | Target::Action(_) => None,
    }
}

/// What an arrow does, in the words of its file. The outer nothing is for a line that says nothing.
pub fn arrow(words: &str) -> Option<Option<Target>> {
    match words {
        "" => None,
        NOTHING => Some(None),
        APPS_MENU => Some(place("mods")),
        ARCHIVE => Some(place("files")),
        words => match DOES.iter().find(|(name, _)| *name == words) {
            Some((_, action)) => Some(Text::whole(action.name()).map(Target::Action)),
            None => row(words).map(Some),
        },
    }
}

/// Nothing when it has no words for that.
pub fn as_arrow(target: Option<&Target>) -> Option<&str> {
    let Some(target) = target else { return Some(NOTHING) };
    match target {
        Target::Place(name) if name.as_str() == "files" => Some(ARCHIVE),
        Target::Action(name) => DOES.iter().find(|(_, action)| action.name() == name.as_str()).map(|(name, _)| *name),
        target => as_row(target),
    }
}

/// The name of an arrow, there and in our file.
pub const fn key(arrow: Arrow) -> &'static str {
    match (arrow.key, arrow.is_held) {
        (Key::Up, false) => "PressUp",
        (Key::Down, false) => "PressDown",
        (Key::Right, false) => "PressRight",
        (Key::Left, false) => "PressLeft",
        (Key::Up, true) => "HoldUp",
        (Key::Down, true) => "HoldDown",
        (Key::Right, true) => "HoldRight",
        (Key::Left, true) => "HoldLeft",
        (Key::Ok | Key::Back, _) => "",
    }
}

/// The arrows in the older file, which is a value as it was in memory: pressed and then held, four keys, 64 bytes each.
pub struct OldArrows<'a>(&'a [u8]);

impl<'a> OldArrows<'a> {
    const KIND: u8 = 0x14;
    const VERSION: u8 = 1;
    const WORDS: usize = 64;
    pub const SIZE: usize = Arrow::ALL.len() * Self::WORDS;

    pub fn read(file: &'a [u8]) -> Option<Self> {
        let saved = Saved::read(Self::KIND, file).ok()?;
        (saved.version == Self::VERSION && saved.data.len() == Self::SIZE).then_some(Self(saved.data))
    }

    /// What each does, in the words of the file of today.
    pub fn all(&self) -> impl Iterator<Item = (Arrow, &'a str)> {
        Arrow::ALL.into_iter().zip(self.0.chunks(Self::WORDS)).map(|(arrow, words)| {
            let end = words.iter().position(|byte| *byte == 0).unwrap_or(words.len());
            let words = match core::str::from_utf8(&words[..end]).unwrap_or_default() {
                "" => NOTHING,
                "/ext/apps/Misc/nightstand.fap" => "Clock",
                words => RENAMED.iter().find(|(before, _)| *before == words).map_or(words, |(_, now)| now),
            };
            (arrow, words)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_it_has_comes_back_as_it_was() {
        for (name, _) in APPS {
            assert_eq!(row(name).as_ref().and_then(as_row), Some(name));
        }
        for name in [NOTHING, ARCHIVE, "Lock Menu", "Device Info", "NFC", "/ext/apps/Games/snake_game.fap"] {
            assert_eq!(
                arrow(name).and_then(|target| as_arrow(target.as_ref()).map(str::len)),
                Some(name.len()),
                "{name}"
            );
        }
        assert_eq!(favorite(TOKEN).as_ref().and_then(as_favorite), Some(TOKEN));
        assert_eq!(row("SubGHz"), row("Sub-GHz"));
    }
}
