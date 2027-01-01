// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::apdu::{Command, Status};
use oxiflipper_nfc::blocks::{Application, Message, Work};

use crate::commands::{APPLICATION, CARD, CONTAINER_FILE, MOST_AT_ONCE, READ, SELECT, UPDATE};
use crate::{Container, Tag};

/// The bytes for these are Momentum's.
const NOT_KNOWN: Status = Status(0x6800);
const NOT_HERE: Status = Status(0x6A81);
const WRONG_PARAMETERS: Status = Status(0x6A86);
/// Of ISO7816-4: it takes a key that the reader does not have.
const NOT_ALLOWED: Status = Status(0x6982);

/// The tag for a reader. What the reader writes goes into the [`Tag`].
#[derive(Debug)]
pub struct Emulated<'r, 'a> {
    tag: &'r mut Tag<'a>,
    selected: Selected,
    has_changed: bool,
}

/// What the reader selected last, for who cannot keep an [`Emulated`] between two commands.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Place(Selected);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Selected {
    #[default]
    Card,
    Application,
    Container,
    Message,
}

impl<'r, 'a> Emulated<'r, 'a> {
    pub fn new(tag: &'r mut Tag<'a>) -> Self {
        Self::at(tag, Place::default())
    }

    /// Goes on where the last one was.
    pub fn at(tag: &'r mut Tag<'a>, Place(selected): Place) -> Self {
        Self { tag, selected, has_changed: false }
    }

    pub fn place(&self) -> Place {
        Place(self.selected)
    }

    pub fn tag(&self) -> &Tag<'a> {
        self.tag
    }

    pub fn has_changed(&self) -> bool {
        self.has_changed
    }

    /// What it says about itself: what the card said, but never more than there is room for.
    fn container(&self) -> Container {
        let container = self.tag.container.unwrap_or(Container::DEFAULT);
        Container {
            most_read: container.most_read.min(MOST_AT_ONCE),
            most_written: container.most_written.min(MOST_AT_ONCE),
            size: container.size.min(self.tag.room() + 2),
            ..container
        }
    }

    fn select(&mut self, command: &Command<'_>) -> Status {
        let is_in = self.selected != Selected::Card;
        let selected = match (command.parameters[0], command.data) {
            (4, data) if *data == APPLICATION => Selected::Application,
            (4, data) if *data == CARD => Selected::Card,
            (0, [0x3F, 0x00]) => Selected::Card,
            (0, [0xE1, 0x10]) => Selected::Application,
            (0 | 2, &[high, low]) if is_in => match u16::from_be_bytes([high, low]) {
                CONTAINER_FILE => Selected::Container,
                file if file == self.container().file => Selected::Message,
                _ => return Status::NOT_FOUND,
            },
            _ => return Status::NOT_FOUND,
        };
        self.selected = selected;
        Status::DONE
    }

    fn read(&self, start: usize, most: usize, answer: &mut Message) -> Status {
        let most = most.min(MOST_AT_ONCE.into());
        match self.selected {
            Selected::Container => match self.container().bytes().get(start..) {
                Some(rest) if !rest.is_empty() => {
                    answer.extend(&rest[..rest.len().min(most)]);
                    Status::DONE
                }
                _ => Status::WRONG_PLACE,
            },
            Selected::Message if self.container().reading != 0 => NOT_ALLOWED,
            Selected::Message => {
                let length = self.tag.length.to_be_bytes();
                // A reader can look at what it wrote before it says how long that is.
                let end = usize::from(self.tag.length.max(self.tag.known)) + 2;
                if start >= end {
                    return Status::WRONG_PLACE;
                }
                let end = end.min(start + most);
                // It gives no part of a message that it does not have whole.
                if end > usize::from(self.tag.known) + 2 {
                    return NOT_ALLOWED;
                }
                answer.extend(&length[start.min(2)..end.min(2)]);
                answer.extend(&self.tag.memory[start.max(2) - 2..end.max(2) - 2]);
                Status::DONE
            }
            Selected::Card | Selected::Application => Status::NOT_FOUND,
        }
    }

    fn write(&mut self, start: usize, data: &[u8]) -> Status {
        match self.selected {
            Selected::Container => return NOT_HERE,
            Selected::Message => {}
            Selected::Card | Selected::Application => return Status::NOT_FOUND,
        }
        let container = self.container();
        if container.writing != 0 {
            return NOT_ALLOWED;
        }
        if start + data.len() > usize::from(container.size) {
            return Status::WRONG_PLACE;
        }
        let (first, rest) = data.split_at(data.len().min(2_usize.saturating_sub(start)));
        let mut length = self.tag.length.to_be_bytes();
        length.iter_mut().skip(start).zip(first).for_each(|(place, byte)| *place = *byte);
        // Only its own two bytes change it, so a message that is written by halves is none.
        let length = u16::from_be_bytes(length);
        if length > container.room() {
            return Status::WRONG_PLACE;
        }

        if !rest.is_empty() {
            let start = start.max(2) - 2;
            let end = start + rest.len();
            let known = usize::from(self.tag.known);
            // Nobody wrote these, so they are as on a new card.
            self.tag.memory[known.min(start)..start].fill(0);
            self.tag.memory[start..end].copy_from_slice(rest);
            self.tag.known = known.max(end) as u16;
        }
        if length > self.tag.known {
            self.tag.memory[usize::from(self.tag.known)..usize::from(length)].fill(0);
            self.tag.known = length;
        }
        (self.tag.length, self.tag.is_length_told) = (length, true);
        self.has_changed = true;
        Status::DONE
    }
}

impl Application for Emulated<'_, '_> {
    fn chosen(&mut self) {
        self.selected = Selected::Card;
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        let status = match Command::read(command) {
            _ if !matches!(command, [0, SELECT | READ | UPDATE, _, _, ..]) => NOT_KNOWN,
            None => WRONG_PARAMETERS,
            Some(command) => match (command.instruction, command.parameters) {
                (SELECT, _) => self.select(&command),
                (_, [0x80..=0xFF, _]) => NOT_HERE,
                (READ, start) => {
                    let most = command.expects.unwrap_or(0) as usize;
                    self.read(u16::from_be_bytes(start).into(), most, answer)
                }
                (_, start) => self.write(u16::from_be_bytes(start).into(), command.data),
            },
        };
        status.end(answer);
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}
