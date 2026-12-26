// SPDX-License-Identifier: GPL-3.0-only

//! The cards that the oracle has read, and a reader for them.

#![allow(dead_code, reason = "each file of tests uses a part")]

use std::cell::Cell;
use std::rc::Rc;

use oxiflipper_desfire::{Loading, Memory, Reading, Saved};
use oxiflipper_files::Error;
use oxiflipper_golden::{Case, open};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Ats, CardA, Message, Work};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Card, Frame, Protocol, Technology, Trouble, a};

/// A card that says what it has written down. It looks for a command from the last one on, because the same one has
/// another answer in each application, and from the start when it is chosen again.
#[derive(Clone)]
pub struct Script {
    says: Vec<(Vec<u8>, Vec<u8>)>,
    /// None is a card that leaves when it has nothing to say.
    otherwise: Option<Vec<u8>>,
    at: usize,
    pub has_left: Rc<Cell<bool>>,
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

impl Script {
    pub fn of(case: &Case) -> Self {
        let says = case.all("says").filter_map(|line| line.split_once(' '));
        let otherwise = Some(case.get("otherwise")).filter(|text| *text != "-").map(hex);
        Self { says: says.map(|(ask, say)| (hex(ask), hex(say))).collect(), otherwise, at: 0, has_left: Rc::default() }
    }
}

impl Application for Script {
    fn chosen(&mut self) {
        self.at = 0;
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        // Only the one that asks for more is said twice for two answers.
        self.at += usize::from(command == [0xAF]);
        let count = self.says.len();
        let found = (0..count).map(|step| (self.at + step) % count).find(|at| self.says[*at].0 == command);
        if let Some(found) = found {
            self.at = found;
            answer.extend(&self.says[found].1);
            return Work::Done;
        }
        match &self.otherwise {
            Some(otherwise) => {
                answer.extend(otherwise);
                Work::Done
            }
            None => {
                self.has_left.set(true);
                Work::Silence
            }
        }
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

pub fn case(name: &str) -> Case {
    let golden = open("nfc-desfire/desfire");
    let found = golden.cases().iter().find(|case| case.name() == name).expect("it was recorded");
    let mut case = Case::new(name);
    found.fields().for_each(|(key, value)| case.add(key, value));
    case
}

pub const NUMBER: a::Identity =
    a::Identity { uid: a::Uid::Seven([4, 0x11, 0x22, 0x33, 0x44, 0x55, 0x80]), atqa: [0x03, 0x44], sak: 0x20 };

/// The card of the recordings, which takes 64 bytes in a frame.
pub fn chip<A: Application>(identity: a::Identity, application: A) -> a::Chip<Answering<A>> {
    let ats = Ats::new(&[6, 0x75, 0x77, 0x81, 0x02, 0x80]).expect("a right one");
    a::Chip::new(identity, Answering::new(ats, application))
}

/// A reading, and the file of it.
#[derive(PartialEq, Eq, Debug)]
pub struct Read {
    pub result: Option<Result<(), Trouble>>,
    pub is_whole: bool,
    /// None is when not even the version came.
    pub file: Option<String>,
}

/// Lets the cards stay for so many steps. The reading goes on without them until it gives up.
pub fn read(cards: &mut [&mut dyn Card], room: &mut [u8], stay: usize, mut harms: impl FnMut(&Frame) -> Harm) -> Read {
    let mut reader = a::Reader::new(Asking::new(Reading::new(Memory::new(room))));
    let mut field: Vec<(Technology, &mut dyn Card)> =
        cards.iter_mut().map(|card| (Technology::A, &mut **card as &mut dyn Card)).collect();
    if !meet(&mut reader, &mut field, &mut harms, stay) {
        meet(&mut reader, &mut [], harms, 1000);
    }
    let result = reader.result();
    let identity = reader.identity().copied();
    let asking = reader.into_dialog();
    let ats = asking.ats().clone();
    let memory = asking.into_talk().into_memory();
    let talk = identity.map(|identity| CardA { identity, ats });
    let file = talk.filter(|_| memory.version().is_some()).map(|talk| write(&talk, &memory));
    Read { result, is_whole: memory.is_whole(), file }
}

pub fn write(talk: &CardA, memory: &Memory<'_>) -> String {
    let card = Saved(talk, memory);
    let mut writer = save(&card);
    let mut text = Vec::new();
    let mut piece = [0; 7];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

pub fn save_again(file: &[u8], room: &mut [u8]) -> Result<String, Error> {
    let mut loading = Loading::new(Memory::new(room));
    load(file, Protocol::Desfire, &mut loading)?;
    let talk = loading.talk().expect("a file that was opened has everything");
    Ok(write(&talk, loading.memory()))
}
