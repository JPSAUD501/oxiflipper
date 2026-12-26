// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Icon, Message, Picture};
use oxiflipper_files::{Error, Fault as Wrong, Line, Part, Reader, Writer};

use crate::{Both, Language};

/// The files of an app. A name is from the folder of the app: `Home.txt`, or `old/Home.txt`. One that starts with `/ext`
/// is from the top of the card: `/ext/subghz/Gate.sub`. Outside of its own folder an app may read the file that the
/// person chose last, in [`Ask::Browse`](crate::Ask::Browse) or to open the app with. Everything else there takes a
/// right: [`Right::AllFiles`](crate::Right::AllFiles) to list and to read, and [`Right::Write`](crate::Right::Write) to
/// change a file or to make one.
///
/// Each call is over when it returns, however long the card takes, so an app has nothing to wait for. While one runs
/// the device still answers Back.
///
/// The card may go away at any time, and the power too. What a call says that it did is on the card. After one that
/// could not say so:
///
/// - [`save`](Files::save), [`rename`](Files::rename), [`replace`](Files::replace), [`delete`](Files::delete) and
///   [`make`](Files::make) are done or were never made. No file is lost, and none is there halfway.
/// - [`add`](Files::add) with up to 512 bytes is there whole or not at all. Of more than that the beginning may be.
///   A file that it was to make may be there with nothing in it.
/// - [`write`](Files::write) changes a file in its place, so what was there before is gone. The file may have the
///   first of the new bytes and the last of the old ones, and changes from one to the other at a multiple of 512. One
///   that makes no sense like that is saved, or made anew with `add` under another name and then given its own with
///   `replace`.
pub trait Files {
    /// Gives what is in a folder, in any order, until `each` says that it is enough. The one of the app is "", and it
    /// is empty when it is not there.
    fn list(&mut self, folder: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble>;

    /// Fills `into` from this place on, and says how much there was. None is the end.
    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble>;

    /// Writes the text that `fill` gives, piece by piece, until it gives none. When it cannot be saved whole, the file
    /// from before is still there. It makes the folder.
    fn save(&mut self, name: &str, over: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble>;

    fn size(&mut self, name: &str) -> Result<u32, Trouble>;

    /// Writes over what a file has from this place on, and says how much of `bytes` that was. The file gets no longer by
    /// it, so at its end that is not all of them.
    fn write(&mut self, name: &str, at: u32, bytes: &[u8]) -> Result<usize, Trouble>;

    /// Puts this at the end of a file, and makes the file and its folder when they are not there.
    fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Trouble>;

    /// Makes a file that has this size from the start, however large, for an image of a disk or for pieces that come in any
    /// order. Nothing is written in it, so it has what the card had there before. A name that is taken is refused.
    fn make(&mut self, name: &str, size: u32) -> Result<(), Trouble>;

    /// Gives a file the name of another one, and takes its place. When there is no other one it is `rename`.
    fn replace(&mut self, name: &str, to: &str) -> Result<(), Trouble>;

    /// Refuses a name that another file has. One that only changes from "home" to "Home" is not another.
    fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble>;

    fn delete(&mut self, name: &str) -> Result<(), Trouble>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub is_folder: bool,
    pub size: u32,
}

/// What a save may take the place of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Over {
    /// It is a new file. With a name that is taken nothing is written.
    Nothing,
    /// It is the same file, as it is now, or a new one when it is not there.
    Itself,
}

/// Why the card did not do it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    NoCard,
    Full,
    /// There is a file with this name.
    Taken,
    /// There is none with this name.
    Gone,
    /// The file says that it is only for reading.
    Protected,
    /// The card cannot have this name, or it leads out of the folder.
    BadName,
    /// The person did not give the app the right to it.
    NotAllowed,
    /// The card, or what it says of its files, is damaged.
    Damaged,
    /// Somebody else has the file, such as the computer that a disk image is lent to.
    InUse,
}

/// Why a file could not be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Card(Trouble),
    Content(Error),
}

impl From<Trouble> for Fault {
    fn from(trouble: Trouble) -> Self {
        Self::Card(trouble)
    }
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        Self::Content(error)
    }
}

const fn message(icon: Icon, heading: &'static str, body: &'static str) -> Message<'static> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}

impl Trouble {
    /// What to tell the person, so that it is said in the same way in every app.
    pub fn message(self, language: Language) -> Message<'static> {
        let words = match self {
            Self::NoCard => Both {
                english: message(Icon::SdCard, "No SD card", "Put one in and try again"),
                portuguese: message(Icon::SdCard, "Sem cartão SD", "Coloque um e tente de novo"),
            },
            Self::Full => Both {
                english: message(Icon::SdCard, "The SD card is full", "Make room and try again"),
                portuguese: message(Icon::SdCard, "O cartão SD está cheio", "Libere espaço e tente de novo"),
            },
            Self::Taken => Both {
                english: message(Icon::Warning, "Name in use", "Nothing was saved"),
                portuguese: message(Icon::Warning, "Nome em uso", "Nada foi salvo"),
            },
            Self::Gone => Both {
                english: message(Icon::Warning, "The file is gone", "It is not on the SD card any more"),
                portuguese: message(Icon::Warning, "O arquivo sumiu", "Ele não está mais no cartão SD"),
            },
            Self::Protected => Both {
                english: message(Icon::Warning, "The file is protected", "It cannot be changed here"),
                portuguese: message(Icon::Warning, "O arquivo é protegido", "Ele não pode ser mudado aqui"),
            },
            Self::BadName => Both {
                english: message(Icon::Warning, "This name does not work", "Choose another one"),
                portuguese: message(Icon::Warning, "Este nome não serve", "Escolha outro"),
            },
            Self::NotAllowed => Both {
                english: message(Icon::Lock, "Not allowed", "You can allow it in Mods"),
                portuguese: message(Icon::Lock, "Não permitido", "Você pode permitir em Mods"),
            },
            Self::Damaged => Both {
                english: message(Icon::SdCard, "SD card error", "It did not do what was asked"),
                portuguese: message(Icon::SdCard, "Erro no cartão SD", "Ele não fez o que foi pedido"),
            },
            Self::InUse => Both {
                english: message(Icon::Warning, "This file is in use", "A computer may have it"),
                portuguese: message(Icon::Warning, "Este arquivo está em uso", "Pode estar no computador"),
            },
        };
        *words.of(language)
    }
}

impl Fault {
    pub fn message(self, language: Language) -> Message<'static> {
        const HEADING: Both<&str> = Both { english: "This file does not open", portuguese: "Este arquivo não abre" };
        let body = match self {
            Self::Card(trouble) => return trouble.message(language),
            Self::Content(Error { fault: Wrong::OtherKind, .. }) => {
                Both { english: "It is of another kind", portuguese: "Ele é de outro tipo" }
            }
            Self::Content(Error { fault: Wrong::OtherVersion(_), .. }) => {
                Both { english: "It is of a version that is not known", portuguese: "A versão dele não é conhecida" }
            }
            Self::Content(Error { fault: Wrong::Missing(_), .. }) => {
                Both { english: "Something is missing in it", portuguese: "Falta alguma coisa nele" }
            }
            Self::Content(_) => {
                Both { english: "What is in it is not right", portuguese: "O conteúdo dele está errado" }
            }
        };
        message(Icon::Warning, HEADING.of(language), body.of(language))
    }
}

/// Reads a file of the Flipper's text format, line by line. A line that is longer than `ROOM` comes in parts.
pub fn read_lines<const ROOM: usize>(
    files: &mut dyn Files,
    name: &str,
    mut each: impl FnMut(Part<'_>) -> Result<(), Error>,
) -> Result<(), Fault> {
    let mut reader = Reader::<ROOM>::new();
    let mut from = 0;
    loop {
        let mut piece = [0; 128];
        let count = files.read(name, from, &mut piece)?;
        if count == 0 {
            break;
        }
        from += count as u32;
        let mut text = &piece[..count];
        while let Some(part) = reader.next(&mut text) {
            each(part)?;
        }
    }
    reader.finish().map_or(Ok(()), |part| each(part).map_err(Fault::from))
}

pub fn save_lines<'a>(
    files: &mut dyn Files,
    name: &str,
    over: Over,
    lines: impl IntoIterator<Item = Line<'a>>,
) -> Result<(), Trouble> {
    let mut writer = Writer::new(lines);
    files.save(name, over, &mut |piece| writer.fill(piece))
}
