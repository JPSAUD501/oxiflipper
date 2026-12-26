// SPDX-License-Identifier: GPL-3.0-only

//! Type 4 Tags. A conversation here is whole commands and their answers: the blocks that carry them are in `nfc-base`.

use std::cell::RefCell;

use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Ats, Message, Talk, Work};
use oxiflipper_nfc::file::load;
use oxiflipper_nfc::{Frame, Protocol, Technology, Trouble, a};
use oxiflipper_type4::{Container, Emulated, Loading, Reading, Tag, Writing};
use serde_json::Value;

use super::{agree, file, saved, talk};
use crate::chance::Chance;
use crate::nfc_base::{hex, unhex};
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

/// As long as a message can be in Momentum's tag.
const ROOM: usize = 2046;
const APPLICATION: &str = "00A4040C07D2760000850101";

fn new_tag<'a>(memory: &'a mut [u8], message: &[u8]) -> Tag<'a> {
    let mut tag = Tag::new(memory);
    tag.renew([1, 2, 3, 4, 5, 6]);
    tag.write_message(|room| {
        room[..message.len()].copy_from_slice(message);
        message.len()
    });
    tag
}

/// The message in a file of Momentum's.
fn message(file: &str) -> Vec<u8> {
    let mut memory = [0; ROOM];
    let mut tag = Tag::new(&mut memory);
    load(file.as_bytes(), Protocol::Type4, &mut Loading::new(&mut tag)).expect("Momentum's file is right");
    tag.message().to_vec()
}

fn a_message(chance: &mut Chance) -> Vec<u8> {
    let most = chance.pick(&[1, 20, 300, 700]);
    let length = chance.below(most);
    chance.bytes(length)
}

fn answer(tag: &mut impl Application, command: &str) -> String {
    let mut answer = Message::new();
    match tag.command(&unhex(command), &mut answer) {
        Work::Done => hex(&answer),
        _ => "-".to_owned(),
    }
}

pub fn compare(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Vec<Tally> {
    let mut tallies = vec![any_commands(oracle, chance, 8 * count)];
    tallies.extend(both_ways(oracle, chance, count));
    tallies.push(formatting(oracle, chance, count));
    tallies
}

/// Any commands to our tag and to Momentum's.
fn any_commands(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Any commands to both Type 4 Tags");
    for _ in 0..count {
        let old = a_message(chance);
        let mut memory = [0; ROOM];
        let mut tag = new_tag(&mut memory, &old);
        let before = file(&tag);
        let commands = some_commands(chance);
        let mut ours = Emulated::new(&mut tag);
        let mut so_far = SoFar::default();
        for at in 0..commands.len() {
            let command = &commands[at];
            let said = answer(&mut ours, command);
            let why = so_far.why(&unhex(command));
            let words = commands[..=at].join(" ");
            let theirs = match oracle.ask(&format!("nfc-ultralight card {before} {words}")) {
                Ok(theirs) => theirs,
                Err(Crash(place)) => {
                    tally.differ(&format!("{} stops it at {place}", name(command)), why, || words);
                    break;
                }
            };
            let lines = talk(&theirs);
            let heard = lines.last().and_then(|line| line.strip_prefix("card ")).unwrap_or("-");
            if said != heard {
                tally.differ(name(command), why, || {
                    format!("ours {said}, theirs {heard}, in {words} with {}", old.len())
                });
                break;
            }
            tally.same(name(command));
        }
    }
    tally
}

fn some_commands(chance: &mut Chance) -> Vec<String> {
    let mut commands = vec![APPLICATION.to_owned()];
    for _ in 0..1 + chance.below(8) {
        let start = chance.pick(&[0, 0, 0, 1, 2, 2, 3, 15, 100, 2040]) as u16;
        let length = chance.pick(&[1, 2, 2, 3, 15, 60, 200]);
        let bytes = chance.bytes(length);
        let most = chance.byte();
        commands.push(match chance.below(16) {
            0 => APPLICATION.to_owned(),
            1 => "00A4040007D276000085010000".to_owned(),
            2 => chance.pick(&["00A4000C023F00", "00A4000C02E110", "00A4000C021234", "00A4040C021234"]).to_owned(),
            3 => "00A4000C02E103".to_owned(),
            4..=6 => chance.pick(&["00A4000C02E104", "00A4020C02E104"]).to_owned(),
            7..=9 => format!("00B0{start:04X}{most:02X}"),
            10 => format!("00B0{start:04X}00{:04X}", chance.pick(&[0, 10, 300])),
            11..=13 => format!("00D6{start:04X}{:02X}{}", bytes.len(), hex(&bytes)),
            14 => format!("00D600000200{most:02X}"),
            _ => hex(&bytes),
        });
    }
    commands
}

fn name(command: &str) -> &'static str {
    match command.get(..4) {
        Some("00A4") => "SELECT",
        Some("00B0") => "READ BINARY",
        Some("00D6") => "UPDATE BINARY",
        _ => "something else",
    }
}

/// What was written so far that Momentum's tag has otherwise than ours.
#[derive(Default)]
struct SoFar {
    written: Option<&'static str>,
}

impl SoFar {
    /// Why Momentum's tag does another thing with this command.
    fn why(&mut self, command: &[u8]) -> Option<&'static str> {
        let written = match *command {
            [] | [_] | [_, _] | [_, _, _] => return Some("it says nothing to what is no whole command"),
            [0, 0xB0, _, _, 0, 0, 1..=246] | [0, 0xB0, _, _, 1..=246] => return self.written,
            [0, 0xB0, ..] => return Some("it has no room for so much at once"),
            [0, 0xD6, 0, 1, ..] => "it takes the second byte of the length for the first",
            [0, 0xD6, 0, 0, 1, _] => "it takes a byte more than there is for the length",
            [0, 0xD6, 0, 0, _, high, low, ..] if usize::from(u16::from_be_bytes([high, low])) > ROOM => {
                "it takes a length that its file has no room for"
            }
            [0, 0xD6, ..] => {
                self.written = self.written.or(Some("whatever is written makes its message longer"));
                return None;
            }
            _ => return None,
        };
        self.written = Some(written);
        self.written
    }
}

/// Momentum's tag, as one of our applications.
struct TheirTag<'a> {
    oracle: &'a RefCell<&'a mut Oracle>,
    file: String,
    words: Vec<String>,
}

impl TheirTag<'_> {
    fn ask(&self) -> Value {
        let question = format!("nfc-ultralight card {} {}", self.file, self.words.join(" "));
        match self.oracle.borrow_mut().ask(&question) {
            Ok(answer) => answer,
            Err(crash) => panic!("{} at {question}", crash.0),
        }
    }
}

impl Application for TheirTag<'_> {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        self.words.push(hex(command));
        let value = self.ask();
        match talk(&value).last().and_then(|line| line.strip_prefix("card ")) {
            Some(said) => answer.extend(&unhex(said)),
            None => return Work::Silence,
        }
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

/// Lets one of our readers talk with a tag.
fn talk_with<T: Talk, A: Application>(
    talk: T,
    card: &(a::Identity, Ats),
    tag: A,
) -> (Result<(), Trouble>, T, a::Chip<Answering<A>>) {
    let mut reader = a::Reader::new(Asking::new(talk));
    let mut chip = a::Chip::new(card.0, Answering::new(card.1.clone(), tag));
    let is_over = meet(&mut reader, &mut [(Technology::A, &mut chip)], |_: &Frame| Harm::None, 50_000);
    assert!(is_over, "it never ends");
    (reader.result().expect("it is over"), reader.into_dialog().into_talk(), chip)
}

/// What a tag of ours says to a talk of Momentum's reader.
fn answers(tag: &mut impl Application, talk: &[&str]) -> Vec<String> {
    talk.iter().filter_map(|line| line.strip_prefix("reader ")).map(|command| answer(tag, command)).collect()
}

fn outcome(value: &Value) -> &str {
    value["outcome"].as_str().expect("it has an outcome")
}

/// Every reader and writer with every tag. What comes out is the message.
fn both_ways(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Vec<Tally> {
    let mut reading = Tally::new("Reading a Type 4 Tag: ours and Momentum's, with ours and Momentum's");
    let mut writing = Tally::new("Writing a Type 4 Tag: ours and Momentum's, on ours and Momentum's");
    for _ in 0..count {
        let (old, new) = (a_message(chance), a_message(chance));
        let mut memory = [0; ROOM];
        let tag = new_tag(&mut memory, &old);
        let (card, before) = ((tag.identity, tag.ats.clone()), file(&tag));
        let mut memory = [0; ROOM];
        let after = file(&new_tag(&mut memory, &new));
        let about = |said: String| format!("{said} for {} and {}", hex(&old), hex(&new));

        let (value, ()) = agree(oracle, &format!("nfc-ultralight type4 read {before}"), |talk| {
            let mut memory = [0; ROOM];
            (answers(&mut Emulated::new(&mut new_tag(&mut memory, &old)), talk), ())
        });
        tell(
            &mut reading,
            "Momentum's reader with our tag",
            outcome(&value) == "read" && message(&saved(&value)) == old,
            || about(value.to_string()),
        );
        let (value, left) = agree(oracle, &format!("nfc-ultralight type4 write {before} {after}"), |talk| {
            let mut memory = [0; ROOM];
            let mut tag = new_tag(&mut memory, &old);
            (answers(&mut Emulated::new(&mut tag), talk), tag.message().to_vec())
        });
        tell(&mut writing, "Momentum's writer with our tag", outcome(&value) == "written" && left == new, || {
            about(value.to_string())
        });

        let oracle = RefCell::new(&mut *oracle);
        let theirs = || TheirTag { oracle: &oracle, file: before.clone(), words: Vec::new() };
        let mut memory = [0; ROOM];
        let mut copy = Tag::new(&mut memory);
        let (result, reader, _) = talk_with(Reading::new(&mut copy), &card, theirs());
        let is_right =
            result.is_ok() && reader.stop().is_none() && reader.tag().is_whole() && reader.tag().message() == old;
        tell(&mut reading, "our reader with Momentum's tag", is_right, || about(format!("{result:?}")));
        let (result, writer, chip) = talk_with(Writing::new(&new, false), &card, theirs());
        let left = message(&saved(&chip.tag().application().ask()));
        tell(
            &mut writing,
            "our writer with Momentum's tag",
            result.is_ok() && writer.stop().is_none() && left == new,
            || about(format!("{result:?} {:?}, left {}", writer.stop(), hex(&left))),
        );
    }
    vec![reading, writing]
}

fn tell(tally: &mut Tally, what: &str, is_right: bool, example: impl FnOnce() -> String) {
    if is_right { tally.same(what) } else { tally.differ(what, None, example) }
}

/// A DESFire that knows what it takes to be a Type 4 Tag, and nothing else. It was not made from our writer or from
/// Momentum's: each only has to bring it to the same end.
#[derive(Clone, Default)]
struct Desfire {
    /// Whether each of these is there: the application, the file that says where the message is, and the message.
    parts: [bool; 3],
    container: Vec<u8>,
    message: Vec<u8>,
    selected: Option<Selected>,
    said_version: usize,
    /// What it was told to make, in the words of the chip.
    made: Vec<String>,
}

#[derive(Clone, Copy)]
enum Selected {
    Application,
    Container,
    Message,
}

impl Application for Desfire {
    fn chosen(&mut self) {
        self.selected = None;
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        // A DESFire EV1 with 4 KB.
        const VERSION: [&[u8]; 3] =
            [&[4, 1, 1, 1, 0, 0x18, 5], &[4, 1, 1, 1, 4, 0x18, 5], &[4, 1, 2, 3, 4, 5, 6, 1, 2, 3, 4, 5, 6, 0x12]];
        let part = |of: &[u8], start: [u8; 2], most: u8| {
            let start = usize::from(u16::from_be_bytes(start));
            of[start..of.len().min(start + usize::from(most))].to_vec()
        };
        let (data, status) = match *command {
            [0x90, 0x60 | 0xAF, 0, 0, 0] => {
                self.said_version = if command[1] == 0x60 { 0 } else { self.said_version + 1 };
                (VERSION[self.said_version].to_vec(), if self.said_version == 2 { [0x91, 0] } else { [0x91, 0xAF] })
            }
            [0x90, 0x64, ..] => (vec![0], [0x91, 0]),
            [0x90, 0x5A | 0xCA | 0xCD, ..] => {
                self.made.push(hex(command));
                match command[1] {
                    0xCA => self.parts[0] = true,
                    0xCD if command[5] == 1 => {
                        (self.parts[1], self.container) = (true, vec![0; usize::from(command[11])]);
                    }
                    0xCD => {
                        let size = u16::from_le_bytes([command[11], command[12]]);
                        (self.parts[2], self.message) = (true, vec![0; size.into()]);
                    }
                    _ => {}
                }
                // In the application that was just made nobody has to select anything.
                (Vec::new(), [0x91, 0])
            }
            [0, 0xA4, _, _, _, ref name @ ..] => {
                let selected = match name {
                    [0xD2, 0x76, 0, 0, 0x85, 1, 1, ..] if self.parts[0] => Some(Selected::Application),
                    [0xE1, 3, ..] if self.parts[1] => Some(Selected::Container),
                    [0xE1, 4, ..] if self.parts[2] => Some(Selected::Message),
                    _ => None,
                };
                self.selected = selected.or(self.selected);
                (Vec::new(), if selected.is_some() { [0x90, 0] } else { [0x6A, 0x82] })
            }
            [0, 0xB0, high, low, most] => match self.selected {
                Some(Selected::Container) => (part(&self.container, [high, low], most), [0x90, 0]),
                Some(Selected::Message) => (part(&self.message, [high, low], most), [0x90, 0]),
                _ => (Vec::new(), [0x69, 0x86]),
            },
            [0, 0xD6, high, low, _, ref data @ ..] => {
                let start = usize::from(u16::from_be_bytes([high, low]));
                match self.selected {
                    Some(Selected::Container) => self.container[start..start + data.len()].copy_from_slice(data),
                    Some(Selected::Message) => self.message[start..start + data.len()].copy_from_slice(data),
                    _ => {}
                }
                (Vec::new(), [0x90, 0])
            }
            _ => (Vec::new(), [0x6D, 0]),
        };
        answer.extend(&data);
        answer.extend(&status);
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

/// Our writer and Momentum's on a DESFire that is no Type 4 Tag yet, or half of one.
fn formatting(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Making a DESFire a Type 4 Tag");
    for at in 0..count {
        let new = a_message(chance);
        let mut memory = [0; ROOM];
        let tag = new_tag(&mut memory, &new);
        let card = (tag.identity, tag.ats.clone());
        let mut blank = Desfire { parts: [at % 3 > 0, at % 3 > 1, false], ..Desfire::default() };
        if blank.parts[1] {
            blank.container = Container { size: 2 + 1024, ..Container::DEFAULT }.bytes().to_vec();
        }
        let (value, theirs) = agree(oracle, &format!("nfc-ultralight type4 write - {}", file(&tag)), |talk| {
            let mut desfire = blank.clone();
            (answers(&mut desfire, talk), desfire)
        });
        let (result, writer, chip) = talk_with(Writing::new(&new, true), &card, blank);
        let ours = chip.tag().application();
        let is_written = outcome(&value) == "written" && result.is_ok() && writer.stop().is_none();
        let is_same =
            (&ours.made, &ours.container, &ours.message) == (&theirs.made, &theirs.container, &theirs.message);
        tell(
            &mut tally,
            ["nothing there", "an application", "all but the message"][at % 3],
            is_written && is_same,
            || {
                let (result, stop) = (result, writer.stop());
                format!(
                    "{result:?} {stop:?} {:?} {}, {} {:?} {}",
                    ours.made,
                    hex(&ours.container),
                    outcome(&value),
                    theirs.made,
                    hex(&theirs.container)
                )
            },
        );
    }
    tally
}
