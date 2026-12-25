// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Drawing;
use oxiflipper_kit::{App, Both, Group, License, Origin, Rights};

use crate::wire::{Bad, Reader, crosses_as};

/// In bytes.
pub const LONGEST_CARD: usize = 1024;
/// The name goes into the question whether an app may do something, and there it has to fit whole.
const LONGEST_NAME: usize = 30;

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
        match A::ICON {
            None => card.byte(0),
            Some(icon) => {
                assert!(icon.width() == ICON && icon.height() == ICON, "an icon has 9 by 9 dots");
                card.byte(1).byte(ICON as u8).byte(ICON as u8).bytes(icon.bits())
            }
        }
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

    const fn text(self, text: &str) -> Self {
        self.bytes(text.as_bytes())
    }

    const fn both(self, text: &Both<&str>) -> Self {
        self.text(text.english).text(text.portuguese)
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

/// Whether it names a file or a folder and nothing else, on any card.
const fn is_plain(name: &str) -> bool {
    let bytes = name.as_bytes();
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
            version: from.take()?,
            made_for: from.take()?,
            maker: from.take()?,
            after: from.take()?,
            source: from.take()?,
            license: from.take()?,
            rights: Rights::from_bits(from.take()?).ok_or(Bad)?,
            icon: from.take()?,
        };
        from.finish()?;
        let is_icon = card.icon.is_none_or(|icon| (icon.width(), icon.height()) == (ICON, ICON));
        let is_right = [card.name.english, card.name.portuguese].into_iter().all(is_name)
            && [card.id, card.folder].into_iter().all(is_plain)
            && is_icon;
        if is_right { Ok(card) } else { Err(Bad) }
    }
}
