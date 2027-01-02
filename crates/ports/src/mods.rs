// SPDX-License-Identifier: GPL-3.0-only

//! The mods on the card: which there are, what each may do, and opening, installing and deleting one.

use core::future::poll_fn;
use core::ops::ControlFlow;
use core::task::{Context, Poll};
use oxiflipper_stays::Stays;

use oxiflipper_design::{Drawing, Fact, Line, Text};
use oxiflipper_nfc::Protocol;
use oxiflipper_storage::Error;

use crate::{Missed, Permit};

/// Whoever has the mods. It keeps one list of all of them, with their names in the language of the device, makes it
/// again only for a file that changed, and does one thing at a time. A work uses it through [`Mods`].
pub trait Shelf {
    /// Asks, and gives the answer when it is there. Until then it is called again with the same question.
    fn poll_ask(&self, cx: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Trouble>>;

    /// Nobody waits for the answer any more. A mod that was open closes, and what it had to save is saved. What was
    /// being installed or deleted was done, or is not done at all.
    fn give_up(&self);
}

/// What is asked. [`Mods`] says what each of them is for.
pub enum Ask<'a> {
    Folders(&'a mut dyn FnMut(&str)),
    List { of: Among<'a>, from: u16, each: &'a mut dyn FnMut(Listed) -> ControlFlow<()> },
    About { which: Which<'a>, show: &'a mut dyn FnMut(About) },
    Trust { key: &'a Key, kin: Kin },
    Allow { key: &'a Key, right: Right, is_allowed: bool },
    Open { key: &'a Key, file: Option<&'a str> },
    Explain { protocol: Protocol, file: &'a str, tell: &'a mut dyn FnMut(Fact<'_>) },
    Install { from: &'a str, folder: &'a str, is_unsigned: bool, progress: &'a mut dyn FnMut(u32, u32) },
    Delete { key: &'a Key, how: Delete, permit: &'a dyn Permit, progress: &'a mut dyn FnMut(u32, u32) },
}

/// What a mod wants to have opened after it, as the person would in Files.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Next {
    /// From `/ext` on. The mod may read it, and it may be gone.
    pub file: Line,
    /// Whether the mod opens again when the person comes back from there, or when the file does not open.
    pub comes_back: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum Answer {
    Done,
    /// It closed, and this is to open now.
    Next(Next),
    /// How many there are in all.
    Count(u16),
    Installed(Installed),
    /// The number in the trash, when it can come back.
    Trashed(Option<u32>),
}

/// What a thing in the list is known by. It is the same when the list changes.
///
/// Which of them it is takes one byte, so a list with nothing in it is that byte everywhere, and is made where it stays.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[repr(u8)]
pub enum Key {
    /// The id that is in its file.
    Mod(Text<32>),
    /// A script that somebody put among the mods, by its path in `apps`. One whose path is longer is not in the list.
    Script(Text<64>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which<'a> {
    Key(&'a Key),
    /// By its file, from anywhere on the card.
    Path(&'a str),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Among<'a> {
    All,
    /// Those in these folders of `apps`, whatever their capitals.
    Folders(&'a [&'a str]),
    /// Those with this in their name, or in the sentence that says what they are for.
    With(&'a str),
    /// Those that are any of these. One that is gone is left out.
    Keys(&'a [Key]),
    /// Those whose packages say that they open this file, by its path from `/ext` on: see [`is_for`]. A script says
    /// nothing about files.
    Opening(&'a str),
}

/// Whether this file is one of those that a mod says it opens. `files` is the end of a name, `.wav`, or a folder of the
/// card with an end, `subghz/playlist/*.txt`, which are the files in it and in its folders.
pub fn is_for(files: &str, path: &str) -> bool {
    let (folder, end) = files.split_once('*').unwrap_or(("", files));
    let (path, folder, end) =
        (path.strip_prefix("/ext/").unwrap_or(path).as_bytes(), folder.as_bytes(), end.as_bytes());
    let has_room = path.len() > folder.len() + end.len() && !end.is_empty();
    has_room
        && path[..folder.len()].eq_ignore_ascii_case(folder)
        && path[path.len() - end.len()..].eq_ignore_ascii_case(end)
}

/// The dots of a picture of 9 by 9, as a [`Drawing`](oxiflipper_design::Drawing) has them.
pub type Dots = [u8; 18];

/// The picture that a mod brought. One without a dot says nothing, so it is none.
pub fn picture(icon: Option<&Dots>) -> Option<Drawing<'_>> {
    let dots = icon.filter(|dots| dots.iter().any(|dots| *dots != 0))?;
    Drawing::of(9, 9, dots)
}

/// The longest name of a mod has 30 letters.
pub type ModName = Text<40>;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Listed {
    pub key: Key,
    pub name: ModName,
    pub icon: Option<Dots>,
    /// With its files.
    pub bytes: u32,
    /// Why it does not run here, as far as its file says it.
    pub refused: Option<Refusal>,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct About {
    pub key: Key,
    pub name: ModName,
    /// One sentence, in the language of the device when the mod has it.
    pub purpose: Text<96>,
    pub version: Text<16>,
    /// Empty when nobody says so.
    pub maker: Text<32>,
    pub trust: Trust,
    /// Of its file.
    pub bytes: u32,
    /// In its folder in `apps_data`. None when there is no such folder, or nothing in it.
    pub file_bytes: Option<u32>,
    /// What that folder is called.
    pub folder: Text<48>,
    /// What the person allowed before, when nobody allowed this one and it could be a newer version of that.
    pub before: Option<ModName>,
    pub rights: Rights,
    pub wiring: Wiring,
    /// Its file says that it sends: by radio, by infrared, over Bluetooth, or as a card in front of a reader. One whose
    /// file does not say so is let send nothing.
    pub transmits: bool,
    /// Its file says that it is a game or that it plays something, whatever folder it is in. The dolphin has points for a
    /// mod that works, and none for the time that one passes with this.
    pub is_for_fun: bool,
    /// The version of Oxiflipper that it is for, and the one that is here.
    pub made_for: Text<16>,
    pub here: Text<16>,
    pub license: Text<24>,
    /// Of its file, from `/ext` on.
    pub path: Text<128>,
    pub refused: Option<Refusal>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Trust {
    /// Somebody we know signed it.
    Checked,
    /// Nobody did, and the person or a program said that this file may open.
    Accepted,
    Unknown,
}

/// Which mod a file is, by the word of the person. Anybody can write the name, the id and the folder of another one in
/// theirs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kin {
    /// One of its own, with a folder and a key of its own.
    Another,
    /// A newer version of [`About::before`], which gets the folder and the key of that one.
    Newer,
}

/// What a mod may do for good, in the order in which a person reads them. Sending is none of them: that is
/// [`About::transmits`], which its page says each time before it opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Right {
    Keyboard,
    AllFiles,
    Write,
    Pins,
    Radio,
    Card,
    Internet,
    /// To be another thing than a keyboard for a computer or a phone: a disk, a serial port, an accessory of its own.
    Accessory,
    /// To answer commands in the terminal while it is open.
    Terminal,
    /// To know which device this is, out of all that there are.
    Identity,
}

impl Right {
    pub const ALL: [Self; 10] = [
        Self::Keyboard,
        Self::AllFiles,
        Self::Write,
        Self::Pins,
        Self::Radio,
        Self::Card,
        Self::Internet,
        Self::Accessory,
        Self::Terminal,
        Self::Identity,
    ];
}

/// What the person said to each right. One that was never asked for has no answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Rights([Option<bool>; Right::ALL.len()]);

impl Rights {
    pub fn get(&self, right: Right) -> Option<bool> {
        self.0[right as usize]
    }

    pub fn set(&mut self, right: Right, is_allowed: bool) {
        self.0[right as usize] = Some(is_allowed);
    }

    /// Those that were asked for, each with the answer.
    pub fn asked(&self) -> impl Iterator<Item = (Right, bool)> + '_ {
        Right::ALL.into_iter().filter_map(|right| Some((right, self.get(right)?)))
    }
}

/// The pins that a mod uses, as they are set for all mods.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Wiring {
    pub bus: Option<Bus>,
    /// By the numbers beside them on the device. 0 is none.
    pub pins: [u8; 6],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Bus {
    Serial,
    Spi,
    I2c,
}

/// Why a mod does not run, or does not go on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Refusal {
    Gone,
    Damaged,
    /// Its file does not say what it is.
    Untold,
    TooOld,
    TooNew,
    OtherFirmware,
    /// It needs something that this version does not have.
    Missing,
    /// It needs files that are not on the card.
    NoFiles,
    OtherDevice,
    /// It is a part of another one, and nothing by itself.
    Part,
    TooBig,
    /// It broke, or did not answer, and was closed.
    Broke,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Trouble {
    NoCard,
    NotFound,
    /// Another mod is open.
    Busy,
    Refused(Refusal),
    /// Nobody we know signed it, and nobody said that it may be so.
    Unsigned,
    Full,
    /// What is open leaves no memory for it.
    NoRoom,
    /// The code for it is not on the card, or is of another version.
    PartMissing,
    Failed,
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        match error {
            Error::Gone | Error::Unknown => Self::NoCard,
            Error::NotFound => Self::NotFound,
            Error::Full | Error::FolderFull | Error::TooLarge | Error::NoLog => Self::Full,
            Error::InUse => Self::Busy,
            _ => Self::Failed,
        }
    }
}

impl From<Missed> for Trouble {
    fn from(missed: Missed) -> Self {
        match missed {
            Missed::Stopped => Self::Failed,
            Missed::Card(error) => error.into(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Installed {
    pub id: Text<32>,
    pub version: Text<16>,
    /// The version whose place it took. That one is in the trash.
    pub replaced: Option<Text<16>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Delete {
    pub is_for_good: bool,
    /// Its folder in `apps_data` stays.
    pub keeps_files: bool,
}

/// The mods, for one work. Dropping any call takes the question back.
pub struct Mods<'p> {
    shelf: &'p dyn Shelf,
}

impl<'p> Mods<'p> {
    pub const fn new(shelf: &'p dyn Shelf) -> Self {
        Self { shelf }
    }

    async fn ask(&mut self, ask: Ask<'_>) -> Result<Answer, Trouble> {
        struct Waiting<'s>(Option<&'s dyn Shelf>);
        impl Drop for Waiting<'_> {
            fn drop(&mut self) {
                if let Some(shelf) = self.0 {
                    shelf.give_up();
                }
            }
        }

        let (shelf, mut ask) = (self.shelf, ask);
        let mut waiting = Waiting(Some(shelf));
        let answer = poll_fn(|cx| shelf.poll_ask(cx, &mut ask)).await;
        waiting.0 = None;
        answer
    }

    async fn count(&mut self, ask: Ask<'_>) -> Result<u16, Trouble> {
        match self.ask(ask).await? {
            Answer::Count(count) => Ok(count),
            _ => Err(Trouble::Failed),
        }
    }

    /// Gives each folder of `apps` with a mod in it, and then how many mods there are, also those in no folder.
    pub async fn folders(&mut self, each: &mut dyn FnMut(&str)) -> Result<u16, Trouble> {
        self.count(Ask::Folders(each)).await
    }

    /// Gives some of them by name, from this row on until `each` breaks, and then how many there are in all.
    pub async fn list(
        &mut self,
        of: Among<'_>,
        from: u16,
        each: &mut dyn FnMut(Listed) -> ControlFlow<()>,
    ) -> Result<u16, Trouble> {
        self.count(Ask::List { of, from, each }).await
    }

    pub async fn about(&mut self, which: Which<'_>) -> Result<About, Trouble> {
        let mut about = None;
        self.ask(Ask::About { which, show: &mut |found| about = Some(found) }).await?;
        about.ok_or(Trouble::NotFound)
    }

    /// The person opens it although nobody we know signed it. It is not asked again until the file is another one. One that
    /// is a newer version of nothing that they allowed is [`Trouble::Unsigned`].
    pub async fn trust(&mut self, key: &Key, kin: Kin) -> Result<(), Trouble> {
        self.ask(Ask::Trust { key, kin }).await.map(drop)
    }

    /// Only the person says this, with a key of the device. It counts at once, also for a mod that is open.
    pub async fn allow(&mut self, key: &Key, right: Right, is_allowed: bool) -> Result<(), Trouble> {
        self.ask(Ask::Allow { key, right, is_allowed }).await.map(drop)
    }

    /// Opens it, and is over when it closed. While it is open it has the display. Whoever has the mods makes the room that
    /// it needs, and asks nobody what to close for it. What does not fit with all else away is [`Refusal::TooBig`].
    /// `file` is one of the person's, from `/ext` on, that it opens with, and that it may read although it is not in its
    /// own folder. It gives what is to open after it.
    pub async fn open(&mut self, key: &Key, file: Option<&str>) -> Result<Option<Next>, Trouble> {
        Ok(match self.ask(Ask::Open { key, file }).await? {
            Answer::Next(next) => Some(next),
            _ => None,
        })
    }

    /// Asks the mods that know such a card what is in this `.nfc` file, one after the other until one says something, and
    /// none of them opens. It gives whether one did. Only those are asked that the person opened before.
    pub async fn explain(
        &mut self,
        protocol: Protocol,
        file: &str,
        tell: &mut dyn FnMut(Fact<'_>),
    ) -> Result<bool, Trouble> {
        let mut is_known = false;
        let tell = &mut |fact: Fact<'_>| {
            is_known = true;
            tell(fact);
        };
        self.ask(Ask::Explain { protocol, file, tell }).await?;
        Ok(is_known)
    }

    /// Puts a file that is on the card in this folder of `apps`. All of it is checked before the one with the same id
    /// goes to the trash.
    pub async fn install(
        &mut self,
        from: &str,
        folder: &str,
        is_unsigned: bool,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<Installed, Trouble> {
        match self.ask(Ask::Install { from, folder, is_unsigned, progress }).await? {
            Answer::Installed(installed) => Ok(installed),
            _ => Err(Trouble::Failed),
        }
    }

    /// The mod and its files, as one thing. One that is open is [`Trouble::Busy`].
    pub async fn delete(
        &mut self,
        key: &Key,
        how: Delete,
        permit: &dyn Permit,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<Option<u32>, Trouble> {
        match self.ask(Ask::Delete { key, how, permit, progress }).await? {
            Answer::Trashed(number) => Ok(number),
            _ => Err(Trouble::Failed),
        }
    }
}
