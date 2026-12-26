// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_desfire::{Memory, Reading, Saved};
use oxiflipper_nfc::blocks::{Application, Message, Work};

use super::{chip, first_lines, is_found_by_momentum, only_in, read, read_by_momentum, save};
use crate::chance::Chance;
use crate::nfc_base::{hex, spaced};
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

const DONE: u8 = 0x00;
const MORE: u8 = 0xAF;
const NEEDS_KEY: u8 = 0xAE;
const NOT_ALLOWED: u8 = 0x9D;
const NO_SUCH_KEY: u8 = 0x40;
const NO_SUCH_COMMAND: u8 = 0x1C;
const WRONG_LIMITS: u8 = 0xBE;
const BROKEN: u8 = 0xF1;

/// What the card says, or the status of its refusal.
type Said<T> = Result<T, u8>;

#[derive(Clone)]
struct File {
    id: u8,
    /// None of the numbers in them are as the card sends them.
    settings: Said<Settings>,
    data: Vec<u8>,
}

#[derive(Clone)]
struct Settings {
    kind: u8,
    sharing: u8,
    /// The first is always there.
    rights: Vec<[u8; 2]>,
    /// As in the file: sizes, limits and the like, each with its name.
    size: u32,
    most: u32,
    limits: [u32; 3],
    has_credit: bool,
    option: [u8; 2],
}

#[derive(Clone)]
struct Part {
    id: [u8; 3],
    opens: Said<()>,
    keys: Said<[u8; 2]>,
    versions: Vec<u8>,
    files: Said<Vec<File>>,
}

/// A whole DESFire, that answers as the datasheets say.
#[derive(Clone)]
pub struct Made {
    version: Vec<u8>,
    free: Said<u32>,
    keys: Said<[u8; 2]>,
    versions: Vec<u8>,
    parts: Vec<Part>,
    now: Option<usize>,
    rest: Vec<u8>,
}

impl Settings {
    fn can_anyone_read(&self) -> bool {
        self.rights.iter().any(|[low, high]| high >> 4 == 0xE || low >> 4 == 0xE)
    }

    fn is_records(&self) -> bool {
        matches!(self.kind, 3 | 4)
    }

    fn answer(&self) -> Vec<u8> {
        let mut answer = vec![self.kind, self.sharing | if self.rights.len() > 1 { 0x80 } else { 0 }];
        answer.extend(self.rights[0]);
        let mut push = |number: u32, count: usize| answer.extend(&number.to_le_bytes()[..count]);
        match self.kind {
            0 | 1 => push(self.size, 3),
            2 => {
                let [high, low, credit] = self.limits;
                [low, high, credit].iter().for_each(|number| push(*number, 4));
                push(self.has_credit.into(), 1);
            }
            3 | 4 => {
                push(self.size, 3);
                push(self.most, 3);
                push(self.limits[0], 3);
            }
            _ => answer.extend(self.option),
        }
        if let [_, more @ ..] = &self.rights[..]
            && !more.is_empty()
        {
            answer.push(more.len() as u8);
            answer.extend(more.concat());
        }
        answer
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!("Type: {:02X}", self.kind),
            format!("Communication Settings: {:02X}", self.sharing),
            format!("Access Rights: {}", spaced(&self.rights.concat())),
        ];
        let mut number = |name: &str, number: u32| lines.push(format!("{name}: {number}"));
        match self.kind {
            0 | 1 => number("Size", self.size),
            2 => {
                number("Hi Limit", self.limits[0]);
                number("Lo Limit", self.limits[1]);
                number("Limited Credit Value", self.limits[2]);
                lines.push(format!("Limited Credit Enabled: {}", self.has_credit));
            }
            3 | 4 => {
                number("Size", self.size);
                number("Max", self.most);
                number("Cur", self.limits[0]);
            }
            _ => {
                lines.push(format!("Key Option: {:02X}", self.option[0]));
                lines.push(format!("Key Version: {:02X}", self.option[1]));
                lines.push("Counter Limit: 0".into());
            }
        }
        lines
    }
}

fn key_lines(scope: &str, keys: Said<[u8; 2]>, versions: &[u8], least: u8, command: u8) -> Vec<String> {
    let [bits, count] = keys.unwrap_or([0, least]);
    let mut lines = vec![format!("{scope} Change Key ID: {:02X}", bits >> 4)];
    for (name, bit) in
        [("Config Changeable", 8), ("Free Create Delete", 4), ("Free Directory List", 2), ("Key Changeable", 1)]
    {
        lines.push(format!("{scope} {name}: {}", bits & bit != 0));
    }
    lines.push(format!("{scope} Flags: {:02X}", count >> 4));
    lines.push(format!("{scope} Max Keys: {:02X}", count & 0x0F));
    if let Err(status) = keys
        && (command == 0x5A || !matches!(status, NEEDS_KEY | NOT_ALLOWED))
    {
        lines.push(format!("{scope} Not Read: {command:02X} {status:02X}"));
    }
    let known = versions.iter().take((count & 0x0F).into()).enumerate();
    lines.extend(known.map(|(key, version)| format!("{scope} Key {key} Version: {version:02X}")));
    lines
}

impl Made {
    /// The right file, by how the lines are written that Momentum has too, and by ours for what was refused.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = first_lines("Mifare DESFire");
        lines.push("# Mifare DESFire specific data".into());
        lines.push(format!("PICC Version: {}", spaced(&self.version)));
        lines.extend(self.free.map(|free| format!("PICC Free Memory: {free}")));
        lines.extend(key_lines("PICC", self.keys, &self.versions, 1, 0x45));
        let parts = if self.is_list_open() { &self.parts[..] } else { &[] };
        lines.push(format!("Application Count: {}", parts.len()));
        if !parts.is_empty() {
            let ids: Vec<u8> = parts.iter().flat_map(|part| part.id).collect();
            lines.push(format!("Application IDs: {}", spaced(&ids)));
        }
        for part in parts {
            let scope = format!("Application {}", hex(&part.id).to_lowercase());
            if let Err(status) = part.opens {
                lines.extend(key_lines(&scope, Err(status), &[], 0, 0x5A));
                continue;
            }
            lines.extend(key_lines(&scope, part.keys, &part.versions, 0, 0x45));
            if part.keys.is_err() {
                continue;
            }
            match &part.files {
                Err(status) => lines.push(format!("{scope} Not Read: 6F {status:02X}")),
                Ok(files) if files.is_empty() => {}
                Ok(files) => {
                    let ids: Vec<u8> = files.iter().map(|file| file.id).collect();
                    lines.push(format!("{scope} File IDs: {}", spaced(&ids)));
                    files.iter().for_each(|file| lines.extend(file.lines(&scope)));
                }
            }
        }
        lines
    }

    fn is_list_open(&self) -> bool {
        self.keys.is_ok_and(|keys| keys[0] & 2 != 0)
    }

    fn files(&self) -> impl Iterator<Item = &File> {
        let parts = self.parts.iter().filter(|part| part.opens.is_ok() && part.keys.is_ok() && self.is_list_open());
        parts.flat_map(|part| part.files.iter().flatten())
    }

    fn part(&self) -> Option<&Part> {
        self.parts.get(self.now?)
    }

    fn file(&self, id: u8) -> Said<&File> {
        let files = self.part().ok_or(BROKEN)?.files.as_ref().map_err(|status| *status)?;
        files.iter().find(|file| file.id == id).ok_or(BROKEN)
    }

    fn say(&mut self, command: &[u8]) -> Said<Vec<u8>> {
        let (keys, versions) = self.part().map_or((self.keys, &self.versions), |part| (part.keys, &part.versions));
        let number = |bytes: &[u8]| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]) as usize;
        match command {
            [0x60] => Ok(self.version.clone()),
            [0x6E] => self.free.map(|free| free.to_le_bytes()[..3].to_vec()),
            [0x45] => keys.map(Vec::from),
            [0x64, key] => versions.get(usize::from(*key)).map(|version| vec![*version]).ok_or(NO_SUCH_KEY),
            [0x6A] if self.is_list_open() => Ok(self.parts.iter().flat_map(|part| part.id).collect()),
            [0x6A] => Err(NEEDS_KEY),
            [0x5A, id @ ..] => {
                let at = self.parts.iter().position(|part| part.id == id).ok_or(BROKEN)?;
                self.parts[at].opens?;
                self.now = Some(at);
                Ok(Vec::new())
            }
            [0x6F] => {
                let files = self.part().ok_or(BROKEN)?.files.as_ref().map_err(|status| *status)?;
                Ok(files.iter().map(|file| file.id).collect())
            }
            [0xF5, id] => self.file(*id)?.settings.as_ref().map(Settings::answer).map_err(|status| *status),
            [instruction @ (0xBD | 0xBB | 0x6C), id, place @ ..] => {
                let file = self.file(*id)?;
                let settings = file.settings.as_ref().map_err(|status| *status)?;
                if !settings.can_anyone_read() {
                    return Err(NEEDS_KEY);
                }
                match (instruction, place, settings.is_records()) {
                    (0x6C, [], _) => Ok(file.data.clone()),
                    (0xBD, place, false) if place.len() == 6 => {
                        let (start, count) = (number(place), number(&place[3..]));
                        file.data.get(start..start + count).map(Vec::from).ok_or(WRONG_LIMITS)
                    }
                    // It counts from the newest one back.
                    (0xBB, place, true) if place.len() == 6 => {
                        let (back, count) = (number(place), number(&place[3..]));
                        let size = settings.size as usize;
                        let end = (settings.limits[0] as usize).checked_sub(back).ok_or(WRONG_LIMITS)?;
                        let start = end.checked_sub(count).ok_or(WRONG_LIMITS)?;
                        Ok(file.data[start * size..end * size].to_vec())
                    }
                    _ => Err(BROKEN),
                }
            }
            _ => Err(NO_SUCH_COMMAND),
        }
    }
}

impl File {
    fn lines(&self, scope: &str) -> Vec<String> {
        let scope = format!("{scope} File {}", self.id);
        let settings = match &self.settings {
            Err(status) => return vec![format!("{scope} Not Read: F5 {status:02X}")],
            Ok(settings) => settings,
        };
        let mut lines: Vec<String> = settings.lines().iter().map(|line| format!("{scope} {line}")).collect();
        if settings.can_anyone_read() && !self.data.is_empty() {
            lines.push(format!("{scope}: {}", spaced(&self.data)));
        }
        lines
    }
}

impl Application for Made {
    fn chosen(&mut self) {
        self.now = None;
        self.rest.clear();
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        // The version comes in three frames, and everything else in as many as it needs.
        let mut length = 59;
        if command != [MORE] {
            match self.say(command) {
                Err(status) => {
                    answer.push(status);
                    return Work::Done;
                }
                Ok(said) => self.rest = said,
            }
        }
        if self.rest == self.version || (self.rest.len() == 21 && self.version.ends_with(&self.rest)) {
            length = 7;
        }
        let now = self.rest.len().min(length);
        answer.push(if now < self.rest.len() { MORE } else { DONE });
        answer.extend(&self.rest[..now]);
        self.rest.drain(..now);
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

fn refusal(chance: &mut Chance) -> u8 {
    chance.pick(&[NEEDS_KEY, NEEDS_KEY, NOT_ALLOWED, NO_SUCH_COMMAND])
}

/// Now and then the card refuses.
fn or_refused<T>(chance: &mut Chance, times: usize, value: T) -> Said<T> {
    if chance.one_in(times) { Err(refusal(chance)) } else { Ok(value) }
}

fn a_file(chance: &mut Chance, id: u8) -> File {
    let kind = chance.pick(&[0, 0, 1, 2, 3, 4, 5]);
    let count = if chance.one_in(3) { 2 + chance.below(2) } else { 1 };
    let rights = (0..count)
        .map(|_| {
            let mut one = || chance.pick(&[0x0, 0x1, 0xE, 0xE, 0xF]);
            [one() << 4 | one(), one() << 4 | one()]
        })
        .collect();
    // One of the third generation can be as long as this, and it has to be asked for in parts.
    let most = if chance.one_in(8) { 1300 } else { 100 };
    let size = if chance.one_in(12) { 0 } else { 1 + chance.below(most) };
    let (size, length) = match kind {
        0 | 1 => (size, size),
        2 => (0, 4),
        3 | 4 => (1 + size / 4, (1 + size / 4) * chance.below(9)),
        // A counter and a signature.
        _ => (0, 12),
    };
    let records = if matches!(kind, 3 | 4) { length / size } else { 0 };
    let limits = if records > 0 { [records as u32, 0, 0] } else { [0; 3] };
    let settings = Settings {
        kind,
        sharing: chance.pick(&[0, 1, 3]),
        rights,
        size: size as u32,
        most: records as u32 + 1,
        limits: if kind == 2 { [0; 3].map(|_| chance.below(1 << 31) as u32) } else { limits },
        has_credit: chance.one_in(2),
        option: [chance.pick(&[0, 2]), chance.byte()],
    };
    File { id, settings: or_refused(chance, 12, settings), data: chance.bytes(length) }
}

pub fn a_card(chance: &mut Chance) -> Made {
    let major = chance.pick(&[0x00, 0x01, 0x12, 0x22, 0x33, 0xA0]);
    let mut version = vec![4, 1, 1, major, 0, 0x18, 5, 4, 1, 1, major, 4, 0x18, 5];
    version.extend(chance.bytes(14));
    let keys = |chance: &mut Chance, count: u8, times: usize| {
        let bits = chance.byte() | if chance.one_in(4) { 0 } else { 2 };
        let count = count | chance.pick(&[0, 0x40, 0x80]);
        or_refused(chance, times, [bits, count])
    };
    let mut parts: Vec<Part> = Vec::new();
    for _ in 0..chance.below(4) {
        let count = if chance.one_in(12) { 0 } else { 1 + chance.below(5) };
        let mut files: Vec<File> = Vec::new();
        for id in 0..chance.below(5) {
            files.push(a_file(chance, id as u8 * 3));
        }
        let id = [chance.byte(), chance.byte(), parts.len() as u8];
        parts.push(Part {
            id,
            opens: or_refused(chance, 12, ()),
            keys: keys(chance, count as u8, 6),
            versions: chance.bytes(count),
            files: or_refused(chance, 12, files),
        });
    }
    let free = 1 + chance.below(1 << 23) as u32;
    Made {
        version,
        free: if major == 0 { Err(NO_SUCH_COMMAND) } else { Ok(free) },
        keys: keys(chance, 1, 8),
        versions: chance.bytes(1),
        parts,
        now: None,
        rest: Vec::new(),
    }
}

/// Why Momentum can have stopped the device, when the card has what stops it.
fn why_it_stopped(card: &Made, Crash(place): &Crash) -> Option<&'static str> {
    let has_no_keys = card.is_list_open()
        && card.parts.iter().any(|part| part.opens.is_ok() && part.keys.is_ok_and(|keys| keys[1] & 0x0F == 0));
    let is_empty = |file: &File| {
        file.settings.as_ref().is_ok_and(|settings| {
            settings.can_anyone_read() && settings.kind != 5 && settings.size == 0 && settings.kind != 2
        })
    };
    let is_at = |line: &str| place.ends_with(line);
    if is_at("mf_desfire_poller_i.c:164") && has_no_keys {
        Some("an application without keys stops Momentum")
    } else if is_at("simple_array.c:26") && card.files().any(is_empty) {
        Some("an empty file that anybody can read stops Momentum")
    } else if is_at("simple_array.c:102") && card.files().any(|file| file.settings.is_err()) {
        Some("a file that does not tell its settings stops Momentum")
    } else {
        None
    }
}

/// Whether the reading ends with a refusal, as far as Momentum can see. Then it says halt in a way that a card does not hear
/// that talks in blocks, wants to choose it again, and gets no answer.
fn ends_with_a_refusal(card: &Made) -> bool {
    let is_other = |keys: Said<[u8; 2]>| keys.is_err_and(|status| status != NEEDS_KEY);
    let of_file = |file: &File| match &file.settings {
        Err(_) => true,
        Ok(settings) => settings.is_records() && settings.can_anyone_read(),
    };
    let of_part = |part: &Part| {
        let is_locked = part.keys == Err(NEEDS_KEY);
        let of_files = part.files.as_ref().map_or(true, |files| files.iter().any(of_file));
        part.opens.is_err() || is_other(part.keys) || (!is_locked && of_files)
    };
    is_other(card.keys) || (card.is_list_open() && card.parts.last().is_some_and(of_part))
}

/// A line that only one of the two files has, and why.
fn why_differs(card: &Made, line: &str, is_ours: bool, error: u64) -> Option<&'static str> {
    let (key, _) = line.split_once(": ")?;
    if key.ends_with("Not Read") {
        return is_ours.then_some("only our file says what the card refused");
    }
    let of_card = !key.starts_with("Application ");
    let file = key.rsplit_once(" File ").and_then(|(scope, file)| {
        let (id, name) = file.split_once(' ').unwrap_or((file, ""));
        let part = card.parts.iter().find(|part| scope.ends_with(&hex(&part.id).to_lowercase()))?;
        let file = part.files.as_ref().ok()?.iter().find(|file| Some(file.id) == id.parse().ok())?;
        Some((file.settings.as_ref().ok()?, name))
    });
    match file {
        Some((settings, "Access Rights")) if settings.rights.len() > 1 => {
            Some("Momentum reads the second rights from one byte too early")
        }
        Some((settings, "")) if settings.is_records() => Some("Momentum asks for as many records as one has bytes"),
        Some((settings, "")) if is_ours && settings.kind == 5 => {
            Some("Momentum does not ask for the data of this kind")
        }
        Some((settings, "")) if is_ours && settings.rights.len() > 1 => {
            Some("Momentum does not see that anybody can read, because of the second rights")
        }
        _ if error != 0 && !of_card => Some("Momentum leaves the application at the first thing that it refuses"),
        _ => None,
    }
}

/// Both readers read the same made-up cards. Each of the two files is held against the right one.
pub fn readings(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("DESFire, read whole");
    for _ in 0..count {
        let made = a_card(chance);
        let right = made.lines();
        let mut card = chip(made.clone());

        let mut room = vec![0; Memory::ROOM_8K];
        let (result, talk, reading) = read(Reading::new(Memory::new(&mut room)), &mut card);
        let memory = reading.into_memory();
        let ours = save(&Saved(&talk, &memory));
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

        if !is_found_by_momentum(oracle, "desfire", &mut card) {
            tally.differ("Momentum does not find it", None, || right.join("\n"));
        }
        let theirs = match read_by_momentum(oracle, "desfire", &mut card) {
            Ok(theirs) => theirs,
            Err(crash) => {
                tally.differ("a card", why_it_stopped(&made, &crash), || format!("{}:\n{}", crash.0, right.join("\n")));
                continue;
            }
        };
        let Some(lines) = theirs.lines.filter(|_| theirs.is_success) else {
            let why = (theirs.error != 0 && ends_with_a_refusal(&made))
                .then_some("Momentum gets nothing when the last thing that it asks for is refused");
            tally.differ("a card", why, || format!("error {}:\n{}", theirs.error, right.join("\n")));
            continue;
        };
        if lines == right {
            tally.same("the same file, and it is right");
            continue;
        }
        let ours = only_in(&right, &lines).map(|line| (line, true));
        for (line, is_ours) in ours.chain(only_in(&lines, &right).map(|line| (line, false))) {
            let why = why_differs(&made, line, is_ours, theirs.error);
            tally.differ("a line", why, || {
                format!("{} {line}, error {}", if is_ours { "+" } else { "-" }, theirs.error)
            });
        }
    }
    tally
}
