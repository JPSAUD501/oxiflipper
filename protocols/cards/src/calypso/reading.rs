// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Trouble;
use oxiflipper_nfc::apdu::{Command, Status, answer};
use oxiflipper_nfc::blocks::{Introduced, Message, Next, Talk};

use super::{File, Memory, Place, RECORD};

/// How often a card is chosen again in all, before it is given up.
const WAKES: u8 = 6;

/// The class of the commands of Calypso.
const CLASS: u8 = 0x94;

/// Where the files for transport are.
const TICKETING: u16 = 0x2000;

/// Reads all [places](Place::all) that a card gives.
#[derive(Clone, Default, Debug)]
pub struct Reading {
    memory: Memory,
    /// How many places are done.
    done: usize,
    open: Open,
    wakes: u8,
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Open {
    #[default]
    Nothing,
    Ticketing,
    File(File),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Open(Open),
    Read(Place),
    Over,
}

impl Reading {
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    pub fn into_memory(self) -> Memory {
        self.memory
    }

    fn step(&self) -> Step {
        let Some(place) = Place::all().nth(self.done) else { return Step::Over };
        match self.open {
            Open::File(file) if file == place.file => Step::Read(place),
            // The chip is outside.
            Open::Nothing | Open::File(File::Chip) if place.file != File::Chip => Step::Open(Open::Ticketing),
            _ => Step::Open(Open::File(place.file)),
        }
    }

    /// Leaves out the rest of the file.
    fn skip(&mut self, file: File) {
        self.done += Place::all().skip(self.done).take_while(|place| place.file == file).count();
    }
}

impl Talk for Reading {
    fn chosen(&mut self, _: Introduced<'_>) {
        self.open = Open::Nothing;
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        if let Some(trouble) = self.trouble.take() {
            self.wakes += 1;
            return if self.wakes > WAKES { Next::Fail(trouble) } else { Next::Wake { turns_off: true } };
        }
        let select = |id: u16, command: &mut Message| {
            let data = &id.to_be_bytes();
            Command { class: CLASS, instruction: 0xA4, parameters: [0, 0], data, expects: Some(256) }.write(command);
        };
        match self.step() {
            Step::Open(Open::File(file)) => select(file.id(), command),
            Step::Open(_) => select(TICKETING, command),
            Step::Read(place) => {
                let parameters = [place.record, 0x04];
                let expects = Some(RECORD as u32);
                Command { class: CLASS, instruction: 0xB2, parameters, data: &[], expects }.write(command);
            }
            // Without it nobody can say what the rest is.
            Step::Over if self.memory.network().is_none() => return Next::Fail(Trouble::OtherKind),
            Step::Over => return Next::Over,
        }
        Next::Send
    }

    fn told(&mut self, message: Result<&[u8], Trouble>) {
        let answer = match message {
            Ok(message) => answer(message),
            Err(trouble) => {
                self.trouble = Some(trouble);
                return;
            }
        };
        let data = answer.filter(|(_, status)| *status == Status::DONE).map(|(data, _)| data);
        match (self.step(), data) {
            // A card that has no such place may have the files outside of it.
            (Step::Open(open), Some(_)) | (Step::Open(open @ Open::Ticketing), None) => self.open = open,
            (Step::Read(place), Some(data)) => {
                self.memory.set(place, data);
                self.done += 1;
            }
            (Step::Open(Open::File(file)) | Step::Read(Place { file, .. }), None) => self.skip(file),
            (Step::Open(Open::Nothing) | Step::Over, _) => {}
        }
    }
}
