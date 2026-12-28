// SPDX-License-Identifier: GPL-3.0-only

//! The key that the screens are about, and how one is made of what somebody typed.

use oxiflipper_design::Line;
use oxiflipper_files::hex_byte;
use oxiflipper_ibutton::{Dallas, Key, Model, Protocol, Rom};
use oxiflipper_ui::{Both, Choice, Stays};

use crate::{
    What,
    words::{OTHER, kind_name, memory_of, name_of},
    work::{New, Piece},
};

/// Where keys are saved, here and in Momentum.
pub(crate) const FOLDER: &str = "/ext/ibutton";
pub(crate) const END: &str = ".ibtn";
/// The last key that was read or typed and that nobody saved yet. It is a file like any other, so it is still there after
/// the device was off, and a program gets at it by its path.
pub(crate) const DRAFT: &str = "/ext/ibutton/.draft.ibtn";

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
#[derive(Stays)]
pub(crate) enum Subject {
    Saved {
        path: Line,
        /// What the file says. There is none until it was read.
        key: Option<Key>,
        revision: u32,
    },
    New(New),
}

impl Subject {
    pub(crate) const fn saved(path: Line) -> Self {
        Self::Saved { path, key: None, revision: 0 }
    }

    pub(crate) const fn key(&self) -> Option<Key> {
        match self {
            Self::Saved { key, .. } => *key,
            Self::New(new) => Some(new.key()),
        }
    }

    /// Where all of it is, also when that is only the draft.
    pub(crate) const fn file(&self) -> Option<&Line> {
        match self {
            Self::Saved { path, .. } => Some(path),
            Self::New(_) => None,
        }
    }

    pub(crate) fn is_draft(&self) -> bool {
        self.file().is_some_and(|path| path.as_str() == DRAFT)
    }

    /// Where the person saved it.
    pub(crate) fn path(&self) -> Option<&Line> {
        self.file().filter(|_| !self.is_draft())
    }

    pub(crate) fn what(&self) -> What {
        match self {
            Self::Saved { path, .. } => What::Saved(path.clone()),
            Self::New(new) => What::New(*new),
        }
    }

    /// Its name, or what tells it from another one while it has none.
    pub(crate) fn title(&self) -> Line {
        match (self.path(), self.key()) {
            (Some(path), _) => Line::of(stem(path.as_str())),
            (None, Some(key)) => name_of(&key),
            (None, None) => Line::default(),
        }
    }

    pub(crate) fn memory(&self) -> usize {
        self.key().map_or(0, |key| memory_of(key.protocol()))
    }

    /// Whether there is a blank that takes its number.
    pub(crate) fn can_be_copied(&self) -> bool {
        matches!(self.key(), Some(Key::Dallas(_)))
    }
}

/// "Gate", of "/ext/ibutton/Gate.ibtn".
pub(crate) fn stem(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    let end = name.len().saturating_sub(END.len());
    match name.get(end..) {
        Some(last) if end > 0 && last.eq_ignore_ascii_case(END) => name.get(..end).unwrap_or(name),
        _ => name,
    }
}

/// The path of a new key. There is none when it would be too long.
pub(crate) fn path_of(name: &str) -> Option<Line> {
    let path = Line::from_format(format_args!("{FOLDER}/{name}{END}"));
    let is_whole = path.as_str().len() == FOLDER.len() + 1 + name.len() + END.len();
    is_whole.then_some(path)
}

/// What is known of a key whose memory could not be read: it is as good as one that has none.
pub(crate) const fn number_only(rom: Rom) -> Key {
    let Dallas { model, rom } = Dallas::of(rom);
    let model = if model.memory().is_some() { Model::Generic } else { model };
    Key::Dallas(Dallas { model, rom })
}

/// The key of this kind with this number. The check of a Dallas key can be left out. There is none when it has another
/// length, or when no real key could have that number, unless it is meant.
pub(crate) fn make(kind: Protocol, number: &[u8], as_typed: bool) -> Option<Key> {
    let Protocol::Dallas(model) = kind else {
        return Key::by_hand(kind, number).filter(|key| as_typed || key.is_right());
    };
    let rom = rom_of(number)?;
    let is_right = rom.is_right() && model.family().is_none_or(|family| family == rom.family());
    (is_right || as_typed).then_some(Key::Dallas(Dallas { model, rom }))
}

/// Out of its eight bytes, or of the seven before the check.
pub(crate) fn rom_of(number: &[u8]) -> Option<Rom> {
    match *number {
        [a, b, c, d, e, f, g] => Some(Rom([a, b, c, d, e, f, g, 0]).corrected()),
        _ => number.try_into().ok().map(Rom),
    }
}

/// What a key says that it is by the first byte.
pub(crate) const DALLAS: &str = "Dallas";

/// By the name of the kind, however it is written.
pub(crate) fn kind_of(name: &str, number: &[u8]) -> Option<Protocol> {
    if name.eq_ignore_ascii_case(DALLAS) {
        return Some(Protocol::Dallas(Model::of_family(*number.first()?)));
    }
    Protocol::ALL.into_iter().find(|kind| name.eq_ignore_ascii_case(kind.name()))
}

/// The bytes that these digits are.
pub(crate) fn bytes_of(digits: &str) -> Option<Piece> {
    let mut bytes = [0; Piece::MOST];
    let count = digits.len() / 2;
    for (at, byte) in bytes.get_mut(..count)?.iter_mut().enumerate() {
        *byte = hex_byte(digits.get(2 * at..2 * at + 2)?).ok()?;
    }
    Piece::new(&bytes[..count])
}

/// What the person has in their hand when they type its number, the common ones first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Kind {
    Ds1990,
    Cyfral,
    Metakom,
    Ds1992,
    Ds1996,
    Ds1971,
    Ds1420,
    Other,
}

impl Choice for Kind {
    const ALL: &'static [Self] = &[
        Self::Ds1990,
        Self::Cyfral,
        Self::Metakom,
        Self::Ds1992,
        Self::Ds1996,
        Self::Ds1971,
        Self::Ds1420,
        Self::Other,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Ds1990 => "ds1990",
            Self::Cyfral => "cyfral",
            Self::Metakom => "metakom",
            Self::Ds1992 => "ds1992",
            Self::Ds1996 => "ds1996",
            Self::Ds1971 => "ds1971",
            Self::Ds1420 => "ds1420",
            Self::Other => "other",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Other => OTHER,
            _ => Both(kind_name(self.protocol()), kind_name(self.protocol())),
        }
    }
}

impl Kind {
    /// Of a key that somebody typed, for the way back to where they chose it.
    pub(crate) fn of(protocol: Protocol) -> Self {
        Self::ALL.iter().copied().find(|kind| kind.protocol() == protocol).unwrap_or(Self::Other)
    }

    pub(crate) const fn protocol(self) -> Protocol {
        match self {
            Self::Ds1990 => Protocol::Dallas(Model::Ds1990),
            Self::Cyfral => Protocol::Cyfral,
            Self::Metakom => Protocol::Metakom,
            Self::Ds1992 => Protocol::Dallas(Model::Ds1992),
            Self::Ds1996 => Protocol::Dallas(Model::Ds1996),
            Self::Ds1971 => Protocol::Dallas(Model::Ds1971),
            Self::Ds1420 => Protocol::Dallas(Model::Ds1420),
            Self::Other => Protocol::Dallas(Model::Generic),
        }
    }

    /// The first byte of its number, which is stamped on the key.
    pub(crate) const fn family(self) -> Option<u8> {
        match self.protocol() {
            Protocol::Dallas(model) => model.family(),
            Protocol::Cyfral | Protocol::Metakom => None,
        }
    }
}
