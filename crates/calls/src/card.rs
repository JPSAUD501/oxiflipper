// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Drawing;
use oxiflipper_kit::{App, Both, Group, License, OldFile, Origin, Rights};

use crate::nfc::Families;
use crate::wire::{Bad, Reader, crosses_as};

/// In bytes.
pub const LONGEST_CARD: usize = 1024;
/// The name goes into the question whether an app may do something, and there it has to fit whole.
const LONGEST_NAME: usize = 30;
/// How long all that an app opens can be together, in bytes, with one between two of them.
pub const LONGEST_OPENS: usize = 96;

/// What a package says about its app: all that the list of apps shows, before any of its code is read.
#[derive(Clone, Copy)]
pub struct Card<'a> {
    /// The name that things have for it, which a person never sees.
    pub id: &'a str,
    pub name: Both<&'a str>,
    pub purpose: Both<&'a str>,
    pub group: Group,
    /// Its folder in `/ext/apps_data`, and the one that an older version of it had, from the root of the card.
    pub folder: &'a str,
    pub old_folder: Option<&'a str>,
    /// The one file that an older version kept, from the root of the card, and what the app calls it now. It is
    /// [`App::OLD_FILE`].
    pub old_file: Option<(&'a str, &'a str)>,
    pub version: &'a str,
    /// The version of Oxiflipper that it was built with.
    pub made_for: &'a str,
    /// Who made it, by their own word.
    pub maker: &'a str,
    /// Whose app it is made after, and where that is.
    pub after: Option<&'a str>,
    pub source: Option<&'a str>,
    pub license: Option<License>,
    pub rights: Rights,
    pub icon: Option<Drawing<'a>>,
    /// The kinds of cards of 13.56 MHz of which it says what is on them. It is [`App::EXPLAINS`].
    pub explains: Families,
    /// The files that it opens, one kind in each line. It is [`App::OPENS`].
    pub opens: &'a str,
}

/// A [`Card`] as the packer finds it in the program: the compiler wrote it.
#[repr(C)]
pub struct Written {
    pub length: u16,
    pub bytes: [u8; LONGEST_CARD],
}

impl Written {
    /// `version` and `maker` are of the package that has the app. A card that makes no sense does not compile.
    pub const fn of<A: App>(version: &str, maker: &str) -> Self {
        let about = &A::ABOUT;
        assert!(is_name(about.name.english) && is_name(about.name.portuguese), "the name has 1 to 30 letters");
        assert!(is_plain(about.id) && is_plain(about.folder), "it is not the name of a file");
        let card = Self { length: 0, bytes: [0; _] };
        let card = card.text(about.id).both(&about.name).both(&about.purpose);
        let card = card
            .byte(group(about.group))
            .text(about.folder)
            .maybe(about.old_folder)
            .old_file(A::OLD_FILE)
            .text(version)
            .text(env!("CARGO_PKG_VERSION"))
            .text(maker);
        let card = match about.origin {
            Origin::Follows { source, authors, license: of, notice: _ } => {
                card.maybe(Some(authors)).maybe(Some(source)).byte(1).byte(license(of))
            }
            Origin::Behavior { source, authors } => card.maybe(Some(authors)).maybe(Some(source)).byte(0),
        };
        let [low, high] = A::RIGHTS.bits().to_le_bytes();
        let card = card.byte(low).byte(high);
        let card = match A::ICON {
            None => card.byte(0),
            Some(icon) => {
                assert!(icon.width() == ICON && icon.height() == ICON, "an icon has 9 by 9 dots");
                card.byte(1).byte(ICON as u8).byte(ICON as u8).bytes(icon.bits())
            }
        };
        let [low, high] = Families::of(A::EXPLAINS).bits().to_le_bytes();
        card.byte(low).byte(high).lines(A::OPENS)
    }

    const fn byte(mut self, byte: u8) -> Self {
        self.bytes[self.length as usize] = byte;
        self.length += 1;
        self
    }

    const fn bytes(self, bytes: &[u8]) -> Self {
        let [low, high] = (bytes.len() as u16).to_le_bytes();
        let mut card = self.byte(low).byte(high);
        let mut at = 0;
        while at < bytes.len() {
            card = card.byte(bytes[at]);
            at += 1;
        }
        card
    }

    const fn lines(self, lines: &[&str]) -> Self {
        let (mut at, mut length) = (0, 0);
        while at < lines.len() {
            assert!(is_kind(lines[at].as_bytes()), "it names no files");
            length += lines[at].len() + (at > 0) as usize;
            at += 1;
        }
        assert!(length <= LONGEST_OPENS, "it opens too many kinds of files");
        let [low, high] = (length as u16).to_le_bytes();
        let mut card = self.byte(low).byte(high);
        at = 0;
        while at < lines.len() {
            if at > 0 {
                card = card.byte(b'\n');
            }
            let (line, mut place) = (lines[at].as_bytes(), 0);
            while place < line.len() {
                card = card.byte(line[place]);
                place += 1;
            }
            at += 1;
        }
        card
    }

    const fn text(self, text: &str) -> Self {
        self.bytes(text.as_bytes())
    }

    const fn both(self, text: &Both<&str>) -> Self {
        self.text(text.english).text(text.portuguese)
    }

    const fn old_file(self, file: Option<OldFile>) -> Self {
        match file {
            Some(OldFile { from, to }) => {
                assert!(is_path(from) && is_path(to), "it is not the name of a file");
                self.byte(1).text(from).text(to)
            }
            None => self.byte(0),
        }
    }

    const fn maybe(self, text: Option<&str>) -> Self {
        match text {
            Some(text) => self.byte(1).text(text),
            None => self.byte(0),
        }
    }
}

const ICON: i32 = 9;

/// Whether a person can read it whole wherever it matters. A letter that nobody sees could hide in it, or turn the others
/// around.
const fn is_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let (mut at, mut letters) = (0, 0);
    while at < bytes.len() {
        if bytes[at] < b' ' || bytes[at] == 0x7F {
            return false;
        }
        // The bytes after the first of a letter all start with these bits.
        letters += (bytes[at] & 0xC0 != 0x80) as usize;
        at += 1;
    }
    letters > 0 && letters <= LONGEST_NAME && bytes[0] != b' ' && bytes[bytes.len() - 1] != b' '
}

/// Whether each part of it is the name of a file or of a folder, so that it leads to nothing outside of where it starts.
const fn is_path(path: &str) -> bool {
    let mut rest = path.as_bytes();
    let mut at = 0;
    while at < rest.len() {
        if rest[at] == b'/' {
            let (part, others) = rest.split_at(at);
            if !is_plain_part(part) {
                return false;
            }
            (rest, at) = (others.split_at(1).1, 0);
        } else {
            at += 1;
        }
    }
    is_plain_part(rest)
}

/// Whether it names a file or a folder and nothing else, on any card.
const fn is_plain(name: &str) -> bool {
    is_plain_part(name.as_bytes())
}

/// Whether it is the end of the name of a file, or a folder of the card and such an end.
const fn is_kind(kind: &[u8]) -> bool {
    let mut at = 0;
    while at < kind.len() && kind[at] != b'*' {
        at += 1;
    }
    let has_folder = at < kind.len();
    let (folder, end) = kind.split_at(if has_folder { at } else { 0 });
    let is_there = match folder {
        [] => !has_folder,
        [inner @ .., b'/'] => match core::str::from_utf8(inner) {
            Ok(inner) => is_path(inner),
            Err(_) => false,
        },
        _ => false,
    };
    let end = if has_folder { end.split_at(1).1 } else { end };
    let mut at = 1;
    while at < end.len() {
        if !(end[at].is_ascii_alphanumeric() || matches!(end[at], b'_' | b'-' | b'.')) {
            return false;
        }
        at += 1;
    }
    is_there && end.len() > 1 && end[0] == b'.'
}

const fn is_plain_part(bytes: &[u8]) -> bool {
    let mut at = 0;
    while at < bytes.len() {
        if !(bytes[at].is_ascii_alphanumeric() || matches!(bytes[at], b'_' | b'-' | b' ' | b'.')) {
            return false;
        }
        at += 1;
    }
    at > 0 && at <= 64 && bytes[0] != b'.' && !matches!(bytes[at - 1], b'.' | b' ')
}

const fn group(group: Group) -> u8 {
    match group {
        Group::Bluetooth => 0,
        Group::Games => 1,
        Group::Gpio => 2,
        Group::IButton => 3,
        Group::Infrared => 4,
        Group::Media => 5,
        Group::Nfc => 6,
        Group::Rfid => 7,
        Group::SubGhz => 8,
        Group::Tools => 9,
        Group::Usb => 10,
    }
}

const fn license(license: License) -> u8 {
    match license {
        License::Gpl3 => 0,
        License::Lgpl3 => 1,
        License::Mit => 2,
        License::Bsd2 => 3,
        License::Bsd3 => 4,
        License::Apache2 => 5,
        License::PublicDomain => 6,
    }
}

// The same numbers as above, which the compiler needs before it runs anything.
crosses_as!(Group {
    0 => Bluetooth,
    1 => Games,
    2 => Gpio,
    3 => IButton,
    4 => Infrared,
    5 => Media,
    6 => Nfc,
    7 => Rfid,
    8 => SubGhz,
    9 => Tools,
    10 => Usb,
});

crosses_as!(License { 0 => Gpl3, 1 => Lgpl3, 2 => Mit, 3 => Bsd2, 4 => Bsd3, 5 => Apache2, 6 => PublicDomain });

impl<'a> Card<'a> {
    /// The rules of [`Written::of`] hold for a card from anywhere.
    pub fn read(bytes: &'a [u8]) -> Result<Self, Bad> {
        let mut from = Reader::new(bytes);
        let both = |from: &mut Reader<'a>| Ok(Both { english: from.take()?, portuguese: from.take()? });
        let card = Self {
            id: from.take()?,
            name: both(&mut from)?,
            purpose: both(&mut from)?,
            group: from.take()?,
            folder: from.take()?,
            old_folder: from.take()?,
            old_file: if from.take()? { Some((from.take()?, from.take()?)) } else { None },
            version: from.take()?,
            made_for: from.take()?,
            maker: from.take()?,
            after: from.take()?,
            source: from.take()?,
            license: from.take()?,
            rights: Rights::from_bits(from.take()?).ok_or(Bad)?,
            icon: from.take()?,
            explains: from.take()?,
            opens: from.take()?,
        };
        from.finish()?;
        let is_icon = card.icon.is_none_or(|icon| (icon.width(), icon.height()) == (ICON, ICON));
        let is_right = [card.name.english, card.name.portuguese].into_iter().all(is_name)
            && [card.id, card.folder].into_iter().all(is_plain)
            && card.old_file.is_none_or(|(from, to)| is_path(from) && is_path(to))
            && (card.opens.is_empty() || card.opens.split('\n').all(|kind| is_kind(kind.as_bytes())))
            && card.opens.len() <= LONGEST_OPENS
            && is_icon;
        if is_right { Ok(card) } else { Err(Bad) }
    }
}
