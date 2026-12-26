// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Trouble;
use oxiflipper_nfc::apdu::{Command, Status};
use oxiflipper_nfc::blocks::{Introduced, Message, Next, Talk};

use crate::commands::{APPLICATION, CONTAINER_FILE, LAST_START, MOST_AT_ONCE, answered, read, select_file};
use crate::version::VersionReader;
use crate::{Container, Stop, Tag};

/// How often the card is chosen again when it falls silent, before something new comes in.
pub const TRIES: u8 = 3;

/// Reads what the chip is, and the message, into a [`Tag`].
///
/// One that already has something in it is gone on with, when it is the same card and its message is as long as it was.
#[derive(Debug)]
pub struct Reading<'r, 'a> {
    tag: &'r mut Tag<'a>,
    stage: Stage,
    version: VersionReader,
    losses: u8,
    /// How much of the message was read at most, so that a card that has to start over each time comes to an end.
    most: u16,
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
    Length,
    Message,
    Over,
}

impl<'r, 'a> Reading<'r, 'a> {
    pub fn new(tag: &'r mut Tag<'a>) -> Self {
        Self {
            tag,
            stage: Stage::Version,
            version: VersionReader::default(),
            losses: 0,
            most: 0,
            wakes: false,
            trouble: None,
            stop: None,
        }
    }

    pub fn tag(&self) -> &Tag<'a> {
        self.tag
    }

    /// Why there is no message, or not all of it. A message for which there is no room is cut without a word here.
    pub fn stop(&self) -> Option<Stop> {
        self.stop
    }

    fn at_once(&self) -> u16 {
        self.tag.container.map_or(1, |container| container.most_read.clamp(1, MOST_AT_ONCE))
    }

    /// Where the next part of the message is in the file.
    fn next(&self) -> u16 {
        2 + self.tag.known
    }

    fn end(&mut self, stop: Stop) -> Stage {
        self.stop = Some(stop);
        Stage::Over
    }

    fn answered(&mut self, data: &[u8], status: Status) -> Stage {
        let is_done = status == Status::DONE;
        match self.stage {
            Stage::Version => match self.version.told(data, status) {
                None => Stage::Version,
                Some(version) => {
                    self.tag.version = version;
                    Stage::Application
                }
            },
            Stage::Application if is_done => Stage::FindContainer,
            Stage::Application => self.end(Stop::NoApplication),
            Stage::FindContainer if is_done => Stage::Container(Container::LENGTH as u16),
            Stage::FindContainer => self.end(Stop::NoContainer),
            Stage::Container(asked) if is_done => match Container::find(data, asked) {
                Ok(container) => {
                    self.tag.container = Some(container);
                    if container.reading == 0 { Stage::FindFile } else { self.end(Stop::Locked) }
                }
                Err(Some(more)) => Stage::Container(more),
                Err(None) => self.end(Stop::NoContainer),
            },
            Stage::Container(_) => self.end(Stop::NoContainer),
            Stage::FindFile if is_done => Stage::Length,
            Stage::FindFile => self.end(Stop::NoFile),
            Stage::Length => match data.first_chunk() {
                Some(length) if is_done => {
                    let length = u16::from_be_bytes(*length);
                    self.tag.is_length_told = true;
                    if self.tag.length != length {
                        (self.tag.length, self.tag.known) = (length, 0);
                    }
                    Stage::Message
                }
                _ => self.end(Stop::Locked),
            },
            Stage::Message if is_done && !data.is_empty() => {
                self.tag.keep(data);
                if self.tag.known > self.most {
                    (self.most, self.losses) = (self.tag.known, 0);
                }
                Stage::Message
            }
            Stage::Message => self.end(Stop::Locked),
            Stage::Over => Stage::Over,
        }
    }
}

impl Talk for Reading<'_, '_> {
    fn chosen(&mut self, card: Introduced<'_>) {
        let Introduced::A(identity, ats) = card else {
            self.trouble = Some(Trouble::OtherKind);
            return;
        };
        if !self.tag.is_empty() && self.tag.is_other(identity) {
            self.trouble = Some(Trouble::OtherCard);
            return;
        }
        let is_as_before = self.tag.identity.uid == identity.uid;
        (self.tag.identity, self.tag.ats) = (*identity, ats.clone());
        if !is_as_before {
            // It may be another phone that made up its number too, and its message has nothing to do with that of before.
            self.tag.clear();
            (self.stage, self.version) = (Stage::Version, VersionReader::default());
        } else if !matches!(self.stage, Stage::Version | Stage::Over) {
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
        let left = self.tag.length.min(self.tag.room()).saturating_sub(self.tag.known);
        if self.stage == Stage::Message && (left == 0 || self.next() > LAST_START) {
            self.stage = Stage::Over;
        }
        match self.stage {
            Stage::Version => self.version.ask(command),
            Stage::Application => Command::select(&APPLICATION).write(command),
            Stage::FindContainer => select_file(CONTAINER_FILE, command),
            Stage::Container(length) => read(0, length, command),
            Stage::FindFile => select_file(self.tag.container.map_or(0, |container| container.file), command),
            Stage::Length => read(0, 2, command),
            Stage::Message => read(self.next(), left.min(self.at_once()), command),
            Stage::Over => return Next::Over,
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
                    self.version = VersionReader::default();
                    // A card can fall silent at a command that it does not know. Noise says nothing about that.
                    if trouble == Trouble::Silent && self.losses == TRIES - 1 {
                        self.stage = Stage::Application;
                    }
                }
            }
        }
    }
}
