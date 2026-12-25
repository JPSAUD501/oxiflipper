// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::a::Identity;
use oxiflipper_nfc::apdu::{Command, Status};
use oxiflipper_nfc::blocks::{Introduced, Message, Next, Talk};
use oxiflipper_nfc::{Bytes, Trouble, a};

use crate::commands::{
    APPLICATION, CONTAINER_FILE, MOST_AT_ONCE, NATIVE_DONE, answered, native, read, select_file, update,
};
use crate::reader::TRIES;
use crate::version::VersionReader;
use crate::{Chip, Container, Stop, Version};

/// The number and the ISO name of the application that a DESFire gets, and its two files. Momentum's numbers.
const NUMBER: [u8; 3] = [0x10, 0xEE, 0xEE];
const NAME: [u8; 2] = [0x10, 0xE1];
const CONTAINER_NUMBER: u8 = 1;
const MESSAGE_NUMBER: u8 = 2;

/// Puts a message on a card, and reads it back.
///
/// The length of the message goes to zero first and to its value last, so a card that leaves too soon has an empty message
/// and never a wrong one. The same writing goes on in a new session, and takes no other card.
#[derive(Debug)]
pub struct Writing<'a> {
    message: &'a [u8],
    formats: bool,
    identity: Option<Identity>,
    stage: Stage,
    phase: Phase,
    version_reader: VersionReader,
    version: Option<Version>,
    container: Option<Container>,
    /// Which parts were made already. One that is still not there then never will be.
    made: [bool; 3],
    losses: u8,
    wakes: bool,
    trouble: Option<Trouble>,
    stop: Option<Stop>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Version,
    Application,
    FindContainer,
    /// As many bytes of it.
    Container(u16),
    FindFile,
    /// At the message itself.
    Message,
    Over,
    // Only for a DESFire that is formatted.
    Card,
    MakeApplication,
    MakeContainer,
    FindNewContainer,
    FillContainer,
    MakeFile,
}

/// What is done with the message. It outlives a card that has to be chosen again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Empty,
    Data(u16),
    Length,
    /// From here on in the file, which has the length in front.
    Check(u16),
}

impl<'a> Writing<'a> {
    /// `formats` lets it make the application on a DESFire that has none. That takes room on the card, and only whoever has
    /// the key of the card can take it away again.
    pub fn new(message: &'a [u8], formats: bool) -> Self {
        Self {
            message,
            formats,
            identity: None,
            stage: Stage::Version,
            phase: Phase::Empty,
            version_reader: VersionReader::default(),
            version: None,
            container: None,
            made: [false; 3],
            losses: 0,
            wakes: false,
            trouble: None,
            stop: None,
        }
    }

    /// Why the message is not on the card. None is when it is, once the session ended well.
    pub fn stop(&self) -> Option<Stop> {
        self.stop
    }

    pub fn version(&self) -> Option<&Version> {
        self.version.as_ref()
    }

    /// What the card says about its message, such as how long one can be.
    pub fn container(&self) -> Option<&Container> {
        self.container.as_ref()
    }

    /// Whether a card without the application can get one.
    pub fn can_format(&self) -> bool {
        self.version.is_some_and(|version| version.chip() == Chip::Desfire)
    }

    /// How many bytes of the message are on the card.
    pub fn written(&self) -> u16 {
        match self.phase {
            Phase::Empty => 0,
            Phase::Data(at) => at,
            Phase::Length | Phase::Check(_) => self.message.len() as u16,
        }
    }

    fn end(&mut self, stop: Stop) -> Stage {
        self.stop = Some(stop);
        Stage::Over
    }

    /// Something is not there: makes it, if that is allowed and was not done yet.
    fn make(&mut self, part: usize, first: Stage, stop: Stop) -> Stage {
        if self.formats && self.can_format() && !self.made[part] {
            self.made[part] = true;
            return first;
        }
        self.end(stop)
    }

    fn length(&self) -> [u8; 2] {
        (self.message.len() as u16).to_be_bytes()
    }

    /// The next part of what goes to the card or should be there, from the start or from the place where the message starts.
    fn part(&self, start: u16, most: u16) -> &'a [u8] {
        let rest = self.message.get(usize::from(start)..).unwrap_or_default();
        &rest[..rest.len().min(most.clamp(1, MOST_AT_ONCE).into())]
    }

    fn found(&mut self, container: Container) -> Stage {
        self.container = Some(container);
        if self.message.len() > usize::from(container.room()) {
            self.end(Stop::TooLong)
        } else if container.writing != 0 {
            self.end(Stop::Locked)
        } else {
            Stage::FindFile
        }
    }

    fn answered(&mut self, data: &[u8], status: Status) -> Stage {
        let is_done = status == Status::DONE || status == NATIVE_DONE;
        match self.stage {
            Stage::Version => match self.version_reader.told(data, status) {
                None => Stage::Version,
                Some(version) => {
                    self.version = version;
                    Stage::Application
                }
            },
            Stage::Application if is_done => Stage::FindContainer,
            Stage::Application => self.make(0, Stage::Card, Stop::NoApplication),
            Stage::FindContainer if is_done => Stage::Container(Container::LENGTH as u16),
            Stage::FindContainer => self.make(1, Stage::MakeContainer, Stop::NoContainer),
            Stage::Container(asked) if is_done => match Container::find(data, asked) {
                Ok(container) => self.found(container),
                Err(Some(more)) => Stage::Container(more),
                Err(None) => self.end(Stop::NoContainer),
            },
            Stage::Container(_) => self.end(Stop::NoContainer),
            Stage::FindFile if is_done => Stage::Message,
            Stage::FindFile => self.make(2, Stage::MakeFile, Stop::NoFile),
            Stage::Message => self.message_answered(data, is_done),
            Stage::Over => Stage::Over,
            // The card has a key that only its owner knows.
            _ if !is_done => self.end(Stop::Locked),
            Stage::Card => Stage::MakeApplication,
            Stage::MakeApplication => Stage::Application,
            Stage::MakeContainer => Stage::FindNewContainer,
            Stage::FindNewContainer => Stage::FillContainer,
            Stage::FillContainer => Stage::FindContainer,
            Stage::MakeFile => Stage::FindFile,
        }
    }

    fn message_answered(&mut self, data: &[u8], is_done: bool) -> Stage {
        let most = self.container.map_or(1, |container| container.most_written);
        let length = self.message.len() as u16;
        self.phase = match self.phase {
            Phase::Check(at) => {
                let wanted = self.length().into_iter().chain(self.message.iter().copied()).skip(at.into());
                if !is_done || data.is_empty() || wanted.zip(data).any(|(wanted, byte)| wanted != *byte) {
                    return self.end(Stop::NotWritten);
                }
                match at.saturating_add(data.len() as u16) {
                    next if next < 2 + length => Phase::Check(next),
                    _ => return Stage::Over,
                }
            }
            _ if !is_done => return self.end(Stop::Locked),
            Phase::Empty if length == 0 => Phase::Check(0),
            Phase::Empty => Phase::Data(0),
            Phase::Data(at) => match at + self.part(at, most).len() as u16 {
                next if next < length => Phase::Data(next),
                _ => Phase::Length,
            },
            Phase::Length => Phase::Check(0),
        };
        self.losses = 0;
        Stage::Message
    }

    fn ask_message(&self, command: &mut Message) {
        let (most_read, most_written) = self.container.map_or((1, 1), |it| (it.most_read, it.most_written));
        match self.phase {
            Phase::Empty => update(0, &[0, 0], command),
            Phase::Data(at) => update(2 + at, self.part(at, most_written), command),
            Phase::Length => update(0, &self.length(), command),
            Phase::Check(at) => {
                let left = 2 + self.message.len() as u16 - at;
                read(at, left.min(most_read.clamp(1, MOST_AT_ONCE)), command);
            }
        }
    }
}

impl Talk for Writing<'_> {
    fn chosen(&mut self, card: Introduced<'_>) {
        let Introduced::A(identity, _) = card else {
            self.trouble = Some(Trouble::OtherKind);
            return;
        };
        let is_made_up = |uid| matches!(uid, a::Uid::Four([8, ..]));
        let known = self.identity.get_or_insert(*identity).uid;
        if known != identity.uid && !(is_made_up(known) && is_made_up(identity.uid)) {
            self.trouble = Some(Trouble::OtherCard);
        }
        if !matches!(self.stage, Stage::Version | Stage::Over) {
            self.stage = Stage::Application;
        }
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        if let Some(trouble) = self.trouble.take() {
            return Next::Fail(trouble);
        }
        if core::mem::take(&mut self.wakes) {
            return Next::Wake { turns_off: self.losses > 1 };
        }
        match self.stage {
            Stage::Version => self.version_reader.ask(command),
            Stage::Application => Command::select(&APPLICATION).write(command),
            Stage::FindContainer | Stage::FindNewContainer => select_file(CONTAINER_FILE, command),
            Stage::Container(length) => read(0, length, command),
            Stage::FindFile => select_file(self.container.map_or(0, |container| container.file), command),
            Stage::Message => self.ask_message(command),
            Stage::Over => return Next::Over,
            Stage::Card => native(0x5A, &[0; 3], command),
            Stage::MakeApplication => {
                let mut data = Bytes::<14>::new();
                data.extend(&NUMBER);
                // Everything can change, with the key of the card. One DES key, and files with ISO names.
                data.extend(&[0x0F, 0x21]);
                data.extend(&NAME);
                data.extend(&APPLICATION);
                native(0xCA, &data, command);
            }
            Stage::MakeContainer => {
                make_file(CONTAINER_NUMBER, CONTAINER_FILE, 0xEEEE, Container::LENGTH as u16, command)
            }
            Stage::FillContainer => update(0, &Container::FORMATTED.bytes(), command),
            Stage::MakeFile => {
                let container = self.container.unwrap_or(Container::FORMATTED);
                make_file(MESSAGE_NUMBER, container.file, 0xEEE0, container.size, command);
            }
        }
        Next::Send
    }

    fn told(&mut self, told: Result<&[u8], Trouble>) {
        match answered(told) {
            Ok((data, status)) => self.stage = self.answered(data, status),
            Err(trouble) => {
                self.losses += 1;
                self.wakes = true;
                if self.losses == TRIES {
                    self.trouble = Some(trouble);
                }
                if self.stage == Stage::Version {
                    self.version_reader = VersionReader::default();
                    self.stage = if self.losses < TRIES - 1 { Stage::Version } else { Stage::Application };
                }
            }
        }
    }
}

/// Makes a file of plain data. `rights` has a digit each for reading, writing, both and changing the rights: E is everyone,
/// and 0 is whoever has that key.
fn make_file(number: u8, name: u16, rights: u16, size: u16, command: &mut Message) {
    let [name_low, name_high] = name.to_le_bytes();
    let [rights_low, rights_high] = rights.to_le_bytes();
    let [low, high] = size.to_le_bytes();
    native(0xCD, &[number, name_low, name_high, 0, rights_low, rights_high, low, high, 0], command);
}
