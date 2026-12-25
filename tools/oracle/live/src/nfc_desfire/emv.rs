// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::rc::Rc;

use oxiflipper_emv::{Reading, Saved};
use oxiflipper_nfc::blocks::{Application, Message, Work};

use super::{chip, first_lines, is_found_by_momentum, only_in, read, read_by_momentum, save};
use crate::chance::Chance;
use crate::nfc_base::spaced;
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

const DIRECTORY: &[u8] = b"2PAY.SYS.DDF01";
const DONE: [u8; 2] = [0x90, 0x00];
const NOT_FOUND: [u8; 2] = [0x6A, 0x82];
const NO_RECORD: [u8; 2] = [0x6A, 0x83];
const NO_DATA: [u8; 2] = [0x6A, 0x81];
const NOT_NOW: [u8; 2] = [0x69, 0x85];
const WRONG_LENGTH: [u8; 2] = [0x67, 0x00];

const LOG_FILE: u8 = 11;

/// The parts of a payment as our file has them: the tag, where it starts and how long it is.
const PAYMENT: [(u32, usize, usize); 6] =
    [(0x9F36, 0, 2), (0x9F02, 2, 6), (0x5F2A, 8, 2), (0x9F1A, 10, 2), (0x9A, 12, 3), (0x9F21, 15, 3)];

fn tag(tag: u32, value: &[u8]) -> Vec<u8> {
    let mut bytes: Vec<u8> = tag.to_be_bytes().into_iter().skip_while(|byte| *byte == 0).collect();
    if value.len() > 127 {
        bytes.push(0x81);
    }
    bytes.push(value.len() as u8);
    bytes.extend(value);
    bytes
}

/// One thing that the card says somewhere, and where. None is in the answer to the options.
#[derive(Clone)]
struct Fact {
    tag: u32,
    value: Vec<u8>,
    /// Which of the records, counted over all files.
    record: Option<usize>,
}

#[derive(Clone)]
pub struct Part {
    id: Vec<u8>,
    label: String,
    name: Option<String>,
    priority: u8,
    opens: bool,
    /// What it wants to hear first: tags and lengths.
    options: Vec<(u32, u8)>,
    profile: [u8; 2],
    is_plain: bool,
    /// The number of a file and of a record in it.
    records: Vec<(u8, u8)>,
    facts: Vec<Fact>,
    /// What it answers when it is asked for that alone.
    data: Vec<(u32, Vec<u8>)>,
    log: Option<Log>,
}

#[derive(Clone)]
struct Log {
    format: Vec<(u32, u8)>,
    payments: Vec<Vec<u8>>,
}

#[derive(Clone)]
struct Made {
    parts: Vec<Part>,
    now: Option<usize>,
    is_ready: bool,
    /// The last options that a reader told it.
    heard: Rc<RefCell<Vec<u8>>>,
}

fn list(tags: &[(u32, u8)]) -> Vec<u8> {
    tags.iter()
        .flat_map(|(tag, length)| {
            let mut bytes: Vec<u8> = tag.to_be_bytes().into_iter().skip_while(|byte| *byte == 0).collect();
            bytes.push(*length);
            bytes
        })
        .collect()
}

impl Part {
    fn fact(&self, tag: u32) -> Option<&Fact> {
        self.facts.iter().find(|fact| fact.tag == tag)
    }

    fn value(&self, tag: u32) -> Option<&[u8]> {
        let data = self.data.iter().find(|data| data.0 == tag).map(|data| &data.1[..]);
        self.fact(tag).map(|fact| &fact.value[..]).or(data)
    }

    fn opened(&self) -> Vec<u8> {
        let mut inside = tag(0x50, self.label.as_bytes());
        if let Some(name) = &self.name {
            inside.extend(tag(0x9F12, name.as_bytes()));
        }
        if !self.options.is_empty() {
            inside.extend(tag(0x9F38, &list(&self.options)));
        }
        if let Some(log) = &self.log {
            inside.extend(tag(0xBF0C, &tag(0x9F4D, &[LOG_FILE, log.payments.len() as u8])));
        }
        tag(0x6F, &[tag(0x84, &self.id), tag(0xA5, &inside)].concat())
    }

    /// Where the files are: the number of each, its first and last record, and how many of them are signed.
    fn files(&self) -> Vec<u8> {
        let mut files: Vec<[u8; 4]> = Vec::new();
        for (file, record) in &self.records {
            match files.last_mut() {
                Some(last) if last[0] == file << 3 => last[2] = *record,
                _ => files.push([file << 3, *record, *record, 0]),
            }
        }
        files.concat()
    }

    fn facts_of(&self, record: Option<usize>) -> Vec<u8> {
        self.facts.iter().filter(|fact| fact.record == record).flat_map(|fact| tag(fact.tag, &fact.value)).collect()
    }

    /// The right file.
    pub fn lines(&self) -> Vec<String> {
        let text = |bytes: Option<&[u8]>| String::from_utf8(bytes.unwrap_or_default().to_vec()).expect("it is text");
        let two = |tag: u32| self.value(tag).map_or([0; 2], |code| [code[1], code[0]]);
        let (number, expires) = self.number();
        let date = |bytes: Option<&[u8]>| <[u8; 3]>::try_from(bytes.unwrap_or(&[0; 3])).expect("a date");
        let pin = self.value(0x9F17).map_or(255, |tries| tries[0]);
        let mut lines = first_lines("EMV");
        lines.extend(["# EMV specific data:".into(), String::new()]);
        lines.push(format!("Cardholder name: {}", text(self.value(0x5F20)).trim_end()));
        lines.push(format!("Application name: {}", self.name.as_deref().unwrap_or_default()));
        lines.push(format!("Application label: {}", self.label));
        lines.push(format!("PAN length: {}", number.len()));
        lines.push(format!("PAN: {}", spaced(&number)));
        lines.push(format!("AID length: {}", self.id.len()));
        lines.push(format!("AID: {}", spaced(&self.id)));
        lines.push(format!("Application interchange profile: {}", spaced(&self.profile)));
        lines.push(format!("Country code: {}", spaced(&two(0x5F28))));
        lines.push(format!("Currency code: {}", spaced(&two(0x9F42))));
        for (name, [year, month, day]) in [("Expiration", expires), ("Effective", date(self.value(0x5F25)))] {
            lines.push(format!("{name} year: {year:02X}"));
            lines.push(format!("{name} month: {month:02X}"));
            lines.push(format!("{name} day: {day:02X}"));
        }
        lines.push(format!("PIN try counter: {pin}"));
        for (name, tag) in [("Transaction counter", 0x9F36), ("Last online transaction counter", 0x9F13)] {
            lines.extend(
                self.value(tag)
                    .map(|counter| format!("{name}: {}", u32::from(counter[0]) << 8 | u32::from(counter[1]))),
            );
        }
        for (at, payment) in self.log.iter().flat_map(Log::lines).enumerate() {
            lines.push(format!("Transaction {}: {payment}", at + 1));
        }
        lines
    }

    /// The number, and until when the card is good. The second track has both.
    fn number(&self) -> (Vec<u8>, [u8; 3]) {
        let digits: Vec<u8> =
            self.value(0x57).map_or(Vec::new(), |track| track.iter().flat_map(|byte| [byte >> 4, byte & 15]).collect());
        let end = digits.iter().position(|digit| *digit == 0xD);
        let of_track = end.map_or(Vec::new(), |end| {
            digits[..end].chunks(2).map(|two| two[0] << 4 | two.get(1).unwrap_or(&15)).collect()
        });
        let date = end
            .map_or([0; 3], |end| [digits[end + 1] << 4 | digits[end + 2], digits[end + 3] << 4 | digits[end + 4], 0]);
        (
            self.value(0x5A).map_or(of_track, Vec::from),
            self.value(0x5F24).map_or(date, |date| date.try_into().expect("a date")),
        )
    }

    /// The number of the last record that Momentum looks at on its way to the number of the card.
    fn momentum_stops_at(&self) -> Option<usize> {
        let is_seen = |fact: &&Fact| fact.tag == 0x5A || (fact.tag == 0x57 && !self.has_odd_track());
        self.facts.iter().filter(is_seen).map(|fact| fact.record.unwrap_or(0)).min()
    }

    fn has_odd_track(&self) -> bool {
        self.value(0x57).is_some_and(|track| track.iter().any(|byte| byte & 15 == 0xD))
    }

    /// Whether Momentum never comes to a record: it stops at the number, and only looks for a name in files 2 and 3.
    fn is_after_the_number(&self, tag: u32) -> bool {
        let record = self.fact(tag).and_then(|fact| fact.record);
        record.is_some_and(|record| {
            self.momentum_stops_at().is_some_and(|stop| record > stop) && self.records[record].0 > 3
        })
    }
}

impl Log {
    fn lines(&self) -> impl Iterator<Item = String> {
        self.payments.iter().filter_map(|payment| {
            let mut bytes = ["??"; 18].map(str::to_owned);
            let mut rest = &payment[..];
            let mut is_known = false;
            for (tag, length) in &self.format {
                let (value, after) = rest.split_at((*length).into());
                rest = after;
                if let Some((_, start, _)) = PAYMENT.iter().find(|part| part.0 == *tag) {
                    is_known = true;
                    value.iter().enumerate().for_each(|(at, byte)| bytes[start + at] = format!("{byte:02X}"));
                }
            }
            is_known.then(|| bytes.join(" "))
        })
    }
}

impl Made {
    /// The one that the card wants to be taken first.
    fn first(&self) -> &Part {
        let open = self.parts.iter().filter(|part| part.opens);
        open.min_by_key(|part| if part.priority == 0 { 255 } else { part.priority }).expect("one of them opens")
    }

    fn say(&mut self, command: &[u8]) -> Result<Vec<u8>, [u8; 2]> {
        match command {
            [0x00, 0xA4, 0x04, 0x00, length, name @ .., 0x00] if name.len() == usize::from(*length) => {
                (self.now, self.is_ready) = (None, false);
                if name == DIRECTORY {
                    let entries = self.parts.iter().flat_map(|part| {
                        let entry =
                            [tag(0x4F, &part.id), tag(0x50, part.label.as_bytes()), tag(0x87, &[part.priority])];
                        tag(0x61, &entry.concat())
                    });
                    let entries: Vec<u8> = entries.collect();
                    return Ok(tag(0x6F, &[tag(0x84, DIRECTORY), tag(0xA5, &tag(0xBF0C, &entries))].concat()));
                }
                let found = self.parts.iter().position(|part| part.id == name && part.opens);
                self.now = Some(found.ok_or(NOT_FOUND)?);
                Ok(self.parts[found.unwrap_or_default()].opened())
            }
            [0x80, 0xA8, 0, 0, length, 0x83, told, options @ .., 0] => {
                let part = &self.parts[self.now.ok_or(NOT_NOW)?];
                let wanted = part.options.iter().map(|option| usize::from(option.1)).sum::<usize>();
                if options.len() != wanted || usize::from(*told) != wanted || usize::from(*length) != wanted + 2 {
                    return Err(WRONG_LENGTH);
                }
                *self.heard.borrow_mut() = options.to_vec();
                self.is_ready = true;
                Ok(if part.is_plain {
                    tag(0x80, &[&part.profile[..], &part.files()].concat())
                } else {
                    let files = tag(0x94, &part.files());
                    tag(0x77, &[tag(0x82, &part.profile), files, part.facts_of(None)].concat())
                })
            }
            [0x00, 0xB2, record, place, 0] if self.is_ready => {
                let part = &self.parts[self.now.ok_or(NOT_NOW)?];
                let file = place >> 3;
                if let Some(log) = part.log.as_ref().filter(|_| file == LOG_FILE) {
                    let at = usize::from(*record).checked_sub(1).ok_or(NO_RECORD)?;
                    return log.payments.get(at).cloned().ok_or(NO_RECORD);
                }
                let at = part.records.iter().position(|place| *place == (file, *record)).ok_or(NO_RECORD)?;
                Ok(tag(0x70, &part.facts_of(Some(at))))
            }
            [0x80, 0xCA, high, low, 0] => {
                let part = &self.parts[self.now.ok_or(NOT_NOW)?];
                let wanted = u32::from(*high) << 8 | u32::from(*low);
                if let Some(log) = part.log.as_ref().filter(|_| wanted == 0x9F4F) {
                    return Ok(tag(0x9F4F, &list(&log.format)));
                }
                part.data.iter().find(|data| data.0 == wanted).map(|(name, value)| tag(*name, value)).ok_or(NO_DATA)
            }
            _ => Err(NOT_NOW),
        }
    }
}

impl Application for Made {
    fn chosen(&mut self) {
        (self.now, self.is_ready) = (None, false);
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        match self.say(command) {
            Ok(said) => {
                answer.extend(&said);
                answer.extend(&DONE);
            }
            Err(status) => answer.extend(&status),
        }
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

/// Two digits in a byte.
fn decimal(number: usize) -> u8 {
    (number / 10 * 16 + number % 10) as u8
}

fn a_date(chance: &mut Chance) -> [u8; 3] {
    [decimal(20 + chance.below(20)), decimal(1 + chance.below(12)), decimal(1 + chance.below(28))]
}

fn a_text(chance: &mut Chance, words: &[&str]) -> String {
    let count = 1 + chance.below(2);
    (0..count).map(|_| chance.pick(words)).collect::<Vec<_>>().join(" ")
}

fn some_of(chance: &mut Chance, tags: &[(u32, u8)], most: usize) -> Vec<(u32, u8)> {
    let mut left = tags.to_vec();
    (0..chance.below(most.min(tags.len()) + 1))
        .map(|_| {
            let at = chance.below(left.len());
            left.remove(at)
        })
        .collect()
}

/// A number of nobody: it starts with 9999, which no bank has.
fn a_number(chance: &mut Chance, digits: usize) -> Vec<u8> {
    [9, 9, 9, 9].into_iter().chain((4..digits).map(|_| chance.below(10) as u8)).collect()
}

fn pack(digits: &[u8]) -> Vec<u8> {
    digits.chunks(2).map(|two| two[0] << 4 | two.get(1).unwrap_or(&15)).collect()
}

pub fn a_part(chance: &mut Chance, at: usize) -> Part {
    let mut records: Vec<(u8, u8)> = Vec::new();
    for file in 2..=5 {
        if chance.one_in(2) {
            records.extend((1..=1 + chance.below(3)).map(|record| (file, record as u8)));
        }
    }
    let is_plain = chance.one_in(4);
    let mut facts: Vec<Fact> = Vec::new();
    let mut data: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut put = |chance: &mut Chance, tag: u32, value: Vec<u8>, can_be_anywhere: bool| {
        let is_with_options = !is_plain && can_be_anywhere && chance.one_in(3);
        match records.len() {
            0 if is_with_options => facts.push(Fact { tag, value, record: None }),
            0 => {}
            _ if is_with_options => facts.push(Fact { tag, value, record: None }),
            count => facts.push(Fact { tag, value, record: Some(chance.below(count)) }),
        }
    };
    let digits = chance.pick(&[16, 16, 16, 15, 19]);
    let number = a_number(chance, digits);
    let expires = a_date(chance);
    if chance.one_in(2) {
        put(chance, 0x5A, pack(&number), false);
        put(chance, 0x5F24, expires.to_vec(), false);
    }
    if !chance.one_in(3) {
        let [year, month, _] = expires;
        let track = [&number[..], &[0xD, year >> 4, year & 15, month >> 4, month & 15, 2, 0, 1, 0, 0]].concat();
        put(chance, 0x57, pack(&track), true);
    }
    if chance.one_in(2) {
        let name = a_text(chance, &["NOBODY/AT", "MADE/UP", "SOME ONE", "A"]);
        let length = name.len() + chance.below(3);
        put(chance, 0x5F20, format!("{name:length$}").into_bytes(), true);
    }
    for tag in [0x5F28, 0x9F42] {
        if !chance.one_in(3) {
            let code = vec![chance.below(10) as u8, decimal(chance.below(100))];
            put(chance, tag, code, false);
        }
    }
    if !chance.one_in(3) {
        let date = a_date(chance).to_vec();
        put(chance, 0x5F25, date, false);
    }
    let counter = chance.bytes(2);
    if !is_plain && chance.one_in(2) {
        facts.push(Fact { tag: 0x9F36, value: counter, record: None });
    } else if chance.one_in(2) {
        data.push((0x9F36, counter));
    }
    if chance.one_in(2) {
        data.push((0x9F13, chance.bytes(2)));
    }
    if chance.one_in(2) {
        data.push((0x9F17, vec![chance.below(10) as u8]));
    }
    let log = chance.one_in(3).then(|| {
        let known = PAYMENT.map(|(tag, _, length)| (tag, length as u8));
        let mut format = some_of(chance, &known, 6);
        format.extend(some_of(chance, &[(0x9F03, 6), (0x9F27, 1), (0x9C, 1)], 2));
        let length: usize = format.iter().map(|part| usize::from(part.1)).sum();
        let most = if chance.one_in(4) { 20 } else { 8 };
        Log { format, payments: (0..1 + chance.below(most)).map(|_| chance.bytes(length)).collect() }
    });
    let options = [
        (0x9F66, 4),
        (0x9F02, 6),
        (0x9F37, 4),
        (0x5F2A, 2),
        (0x9F1A, 2),
        (0x9A, 3),
        (0x9C, 1),
        (0x95, 5),
        (0x9F59, 3),
        (0x9F40, 5),
        (0x9F35, 1),
        (0x9F4E, 20),
        (0x9F02, 4),
    ];
    let length = 5 + chance.below(9);
    let mut id = chance.bytes(length);
    id[0] = at as u8;
    Part {
        id,
        label: a_text(chance, &["DEBIT", "CREDIT", "MADE UP"]),
        name: chance.one_in(3).then(|| a_text(chance, &["Any day", "Gold"])),
        priority: chance.below(4) as u8,
        opens: !chance.one_in(10),
        options: some_of(chance, &options, 6),
        profile: [chance.byte(), chance.byte()],
        is_plain,
        records,
        facts,
        data,
        log,
    }
}

fn a_card(chance: &mut Chance) -> Made {
    let count = chance.pick(&[1, 1, 2, 3]);
    let mut parts: Vec<Part> = (0..count).map(|at| a_part(chance, at)).collect();
    if parts.iter().all(|part| !part.opens) {
        parts[0].opens = true;
    }
    Made { parts, now: None, is_ready: false, heard: Rc::default() }
}

/// A line of the last application, which is the one that Momentum reads, that only one of the two files has.
fn why_differs(part: &Part, line: &str, is_ours: bool) -> Option<&'static str> {
    let (key, value) = line.split_once(": ")?;
    let is_nothing = value.is_empty() || value.split(' ').all(|byte| byte.trim_matches('0').is_empty());
    match key {
        "PIN try counter" => {
            let right = part.value(0x9F17).map_or(255, |tries| tries[0].into());
            let counter =
                part.value(0x9F36).map_or(0, |counter| u32::from(counter[0]) << 24 | u32::from(counter[1]) << 16);
            let value: u32 = value.parse().ok()?;
            (value == right || value == right | counter).then_some("Momentum writes four bytes where one is")
        }
        "Cardholder name" if part.value(0x5F20)?.contains(&b' ') => Some("Momentum ends a name at the first space"),
        "Application interchange profile" if part.is_plain => {
            Some("Momentum leaves the profile out of an answer without tags")
        }
        _ if is_ours && (key.starts_with("Transaction ") || key.starts_with("Last online ")) => {
            Some("Momentum saves neither the counters nor the payments")
        }
        "PAN" | "PAN length" | "Expiration year" | "Expiration month"
            if part.has_odd_track() && (is_ours || is_nothing) =>
        {
            Some("Momentum does not find an odd number of digits in the second track")
        }
        _ => {
            let tag = match key {
                "Cardholder name" => 0x5F20,
                "Country code" => 0x5F28,
                "Currency code" => 0x9F42,
                "PAN" | "PAN length" => 0x5A,
                _ if key.starts_with("Expiration ") => 0x5F24,
                _ if key.starts_with("Effective ") => 0x5F25,
                _ => return None,
            };
            let is_late = part.is_after_the_number(tag) && (is_ours || is_nothing);
            is_late.then_some("Momentum stops at the record with the number, and later only looks into files 2 and 3")
        }
    }
}

/// Whether two answers are the same but for the end of what the terminal can do besides, which has five bytes.
fn is_only_the_fifth_byte(options: &[(u32, u8)], ours: &[u8], theirs: &[u8]) -> bool {
    let before = options.iter().take_while(|option| **option != (0x9F40, 5));
    let place = before.map(|option| usize::from(option.1)).sum::<usize>() + 4;
    ours.len() == theirs.len() && (0..ours.len()).all(|at| ours[at] == theirs[at] || at == place)
}

/// Both readers read the same made-up cards. Each file is held against the right one of the application that it is about.
pub fn readings(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Bank cards, read whole");
    for _ in 0..count {
        let made = a_card(chance);
        let first = made.first().clone();
        let last = made.parts.last().expect("there is one").clone();
        let heard = made.heard.clone();
        let mut card = chip(made);

        let right = first.lines();
        let (result, talk, reading) = read(Reading::new(), &mut card);
        let ours = save(&Saved(&talk, reading.card()));
        let our_options = heard.take();
        if result != Ok(()) || ours != right {
            tally.differ("ours is wrong", None, || {
                format!(
                    "{result:?}, only ours: {:?}, only right: {:?}",
                    only_in(&ours, &right).collect::<Vec<_>>(),
                    only_in(&right, &ours).collect::<Vec<_>>()
                )
            });
            continue;
        }

        if !is_found_by_momentum(oracle, "emv", &mut card) {
            tally.differ("Momentum does not find it", None, || right.join("\n"));
        }
        let theirs = match read_by_momentum(oracle, "emv", &mut card) {
            Ok(theirs) => theirs,
            Err(Crash(place)) => {
                let has_many = last.log.as_ref().is_some_and(|log| log.payments.len() > 15);
                let is_there = place.contains("emv_poller_i.c:");
                let why = (last.opens && has_many && is_there).then_some("the 16th payment stops Momentum");
                tally.differ("a card", why, || format!("{place}:\n{}", last.lines().join("\n")));
                continue;
            }
        };
        let Some(lines) = theirs.lines.filter(|_| theirs.is_success) else {
            tally.differ("Momentum reads nothing", None, || right.join("\n"));
            continue;
        };
        if !last.opens {
            let is_empty = lines.iter().any(|line| line == "PAN length: 0");
            let why = is_empty.then_some("Momentum takes the last one of the list, which does not open, and no other");
            tally.differ("a card", why, || lines.join("\n"));
            continue;
        }
        if first.id != last.id {
            tally.differ(
                "a card",
                Some("Momentum takes the last application of the list, and not the first by rank"),
                || format!("{:?}", only_in(&right, &lines).collect::<Vec<_>>()),
            );
        } else {
            let theirs = heard.take();
            if theirs != our_options {
                let why = is_only_the_fifth_byte(&last.options, &our_options, &theirs)
                    .then_some("Momentum has four bytes of the terminal, and the fifth is whatever comes after them");
                tally.differ("what the card hears about the terminal", why, || {
                    format!("{:X?}: ours {}, theirs {}", last.options, spaced(&our_options), spaced(&theirs))
                });
            }
        }
        let right = last.lines();
        if lines == right {
            tally.same("the same file, and it is right");
            continue;
        }
        let ours = only_in(&right, &lines).map(|line| (line, true));
        for (line, is_ours) in ours.chain(only_in(&lines, &right).map(|line| (line, false))) {
            let why = why_differs(&last, line, is_ours);
            tally.differ("a line", why, || format!("{} {line}", if is_ours { "+" } else { "-" }));
        }
    }
    tally
}
