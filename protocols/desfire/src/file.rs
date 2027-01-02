// SPDX-License-Identifier: GPL-3.0-only

//! The part of a file that is only of these cards.
//!
//! What Momentum does not say in a file has a line of our own, which it passes over: `Not Read` has the command that got
//! no answer and why, and `Part` the beginning of data that was cut. Momentum shows as many bytes as the settings of a
//! file promise, so it must not take a part for the whole.

use core::fmt::{self, Display};

use oxiflipper_files::{Data, Error, Fault, Line, Part, Value};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::blocks::{self, CardA};
use oxiflipper_nfc::file::{Head, Load, NO_ROOM, Stored, bytes};

use crate::File;
use crate::facts::MOST_RIGHTS;
use crate::memory::{Command, Entries, Kind, Memory, Reason, Status};

const VERSION: &str = "Version";
const FREE_MEMORY: &str = "Free Memory";
const CHANGES: &str = "Change Key ID";
const FLAGS: &str = "Flags";
const MOST_KEYS: &str = "Max Keys";
const COUNT: &str = "Application Count";
const IDS: &str = "Application IDs";
const FILES: &str = "File IDs";
const FILE: &str = "File ";
const FILE_KIND: &str = "Type";
const SHARING: &str = "Communication Settings";
const RIGHTS: &str = "Access Rights";
const PART: &str = "Part";
const NOT_READ: &str = "Not Read";

/// The switches of the keys, in the order of a file, with the bit that each one is.
const SWITCHES: [(&str, u8); 4] = [
    ("Config Changeable", 0x08),
    ("Free Create Delete", 0x04),
    ("Free Directory List", 0x02),
    ("Key Changeable", 0x01),
];

/// The bytes that a line can have and that are only half of one on the card.
const HALVES: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// What the settings of each kind of file have after the rights, in the order of a file, and where it is.
#[derive(Clone, Copy)]
enum Form {
    Number,
    Byte,
    Switch,
}

type Field = (&'static str, usize, Form);

fn fields(kind: u8) -> &'static [Field] {
    match kind {
        0 | 1 => &[("Size", 0, Form::Number)],
        2 => &[
            ("Hi Limit", 4, Form::Number),
            ("Lo Limit", 0, Form::Number),
            ("Limited Credit Value", 8, Form::Number),
            ("Limited Credit Enabled", 12, Form::Switch),
        ],
        3 | 4 => &[("Size", 0, Form::Number), ("Max", 4, Form::Number), ("Cur", 8, Form::Number)],
        5 => &[("Key Option", 0, Form::Byte), ("Key Version", 1, Form::Byte), ("Counter Limit", 2, Form::Number)],
        _ => &[],
    }
}

/// The first words of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    of: Of,
    name: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Of {
    Nothing,
    /// An application, or the card itself.
    Scope(Scope),
    Key(Scope, u8),
    File(Scope, u8),
}

type Scope = Option<[u8; 3]>;

impl From<&'static str> for Key {
    fn from(name: &'static str) -> Self {
        Self { of: Of::Nothing, name }
    }
}

impl oxiflipper_files::Key for Key {}

impl Display for Key {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Of::Scope(scope) | Of::Key(scope, _) | Of::File(scope, _) = self.of {
            match scope {
                None => out.write_str("PICC")?,
                Some([a, b, c]) => write!(out, "Application {a:02x}{b:02x}{c:02x}")?,
            }
        }
        match self.of {
            Of::Nothing => return out.write_str(self.name),
            Of::Scope(_) => {}
            Of::Key(_, key) => write!(out, " Key {key}")?,
            // Its data has a line with no other name.
            Of::File(_, file) if self.name.is_empty() => return write!(out, " File {file}"),
            Of::File(_, file) => write!(out, " File {file}")?,
        }
        write!(out, " {}", self.name)
    }
}

/// What a file has: how the card talks, and what is in it.
#[derive(Clone, Copy, Debug)]
pub struct Saved<'a>(pub &'a CardA, pub &'a Memory<'a>);

impl Stored for Saved<'_> {
    type Key = Key;

    fn protocol(&self) -> Protocol {
        Protocol::Desfire
    }

    fn uid(&self) -> &[u8] {
        self.0.identity.uid.bytes()
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Key>> {
        let Self(talk, memory) = self;
        let own = Lines { rest: memory.entries(), now: None, step: 0, scope: None, has_settings: false, file: None };
        let title = core::iter::once(Line::Comment("Mifare DESFire specific data"));
        let is_cut = memory.gaps().any(|gap| gap.reason == Reason::NoRoom);
        let cut = is_cut.then_some(Line::Comment(NO_ROOM));
        talk.identity.lines().chain(talk.ats.lines()).chain(title).chain(cut).chain(own)
    }
}

struct Lines<'a> {
    rest: Entries<'a>,
    now: Option<(Kind, &'a [u8])>,
    /// Which line of it comes next.
    step: usize,
    scope: Scope,
    /// Whether the settings of the keys were written, of the application or of the card.
    has_settings: bool,
    file: Option<File<'a>>,
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a, Key>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some((kind, bytes)) = self.now {
                let step = self.step;
                self.step += 1;
                if let Some((of, name, data)) = self.line(kind, bytes, step) {
                    return Some(Line::Field(Key { of, name }, data));
                }
            }
            self.has_settings |= matches!(self.now, Some((Kind::KeySettings, _)));
            self.now = Some(self.rest.next()?);
            self.step = 0;
            match self.now {
                Some((Kind::Application, bytes)) => {
                    (self.scope, self.has_settings) = (bytes.first_chunk().copied(), false);
                }
                Some((Kind::File, bytes)) => self.file = Some(File::new(bytes, self.rest)),
                _ => {}
            }
        }
    }
}

/// How many lines the settings of keys have.
const SETTINGS_LINES: usize = 7;

fn half(byte: u8) -> Data<'static> {
    Data::Bytes(&HALVES[usize::from(byte & 0x0F)..][..1])
}

impl<'a> Lines<'a> {
    fn line(&self, kind: Kind, bytes: &'a [u8], step: usize) -> Option<(Of, &'static str, Data<'a>)> {
        let of = Of::Scope(self.scope);
        let file = |id| Of::File(self.scope, id);
        let only = |line| (step == 0).then_some(line);
        match kind {
            Kind::Version => only((of, VERSION, Data::Bytes(bytes))),
            Kind::FreeMemory => only((of, FREE_MEMORY, Data::Number(number(bytes, 0)))),
            Kind::KeySettings => self.settings_line([bytes[0], bytes[1]], step),
            Kind::KeyVersions => Some((Of::Key(self.scope, step as u8), VERSION, Data::Bytes(bytes.get(step..=step)?))),
            Kind::ApplicationIds => match step {
                0 => Some((Of::Nothing, COUNT, Data::Number((bytes.len() / 3) as u32))),
                1 if !bytes.is_empty() => Some((Of::Nothing, IDS, Data::Bytes(bytes))),
                _ => None,
            },
            Kind::Application => None,
            Kind::FileIds if bytes.is_empty() => None,
            Kind::FileIds => only((of, FILES, Data::Bytes(bytes))),
            Kind::File => {
                let of = file(bytes[0]);
                let (rights, fields_of) = bytes[4..].split_at_checked(bytes[3].into())?;
                match step {
                    0 => Some((of, FILE_KIND, Data::Bytes(&bytes[1..2]))),
                    1 => Some((of, SHARING, Data::Bytes(&bytes[2..3]))),
                    2 => Some((of, RIGHTS, Data::Bytes(rights))),
                    _ => fields(bytes[1]).get(step - 3).map(|(name, at, form)| {
                        let data = match form {
                            Form::Number => Data::Number(number(fields_of, *at)),
                            Form::Byte => Data::Bytes(&fields_of[*at..*at + 1]),
                            Form::Switch => Data::Switch(fields_of[*at] & 1 != 0),
                        };
                        (of, *name, data)
                    }),
                }
            }
            Kind::Data if bytes.is_empty() => None,
            Kind::Data => {
                let now = self.file?;
                only((file(now.id()), if now.is_cut() { PART } else { "" }, Data::Bytes(bytes)))
            }
            // It opened once and not again, after the card was lost in between.
            Kind::Gap if self.has_settings && bytes[0] == Command::Open as u8 => {
                only((of, NOT_READ, Data::Bytes(&bytes[..2])))
            }
            Kind::Gap => match (Command::of(bytes[0]), Reason::of(bytes[1]).is_locked(), bytes.get(2)) {
                // Momentum writes this for whatever it could not see the settings of, and opens no file without it.
                (Some(Command::KeySettings | Command::Open), _, None) if step < SETTINGS_LINES => {
                    self.settings_line([0, u8::from(self.scope.is_none())], step)
                }
                (Some(Command::KeySettings), true, None) => None,
                (Some(Command::KeySettings | Command::Open), _, None) => {
                    (step == SETTINGS_LINES).then_some((of, NOT_READ, Data::Bytes(&bytes[..2])))
                }
                (Some(Command::Applications), true, _) => only((Of::Nothing, COUNT, Data::Number(0))),
                (Some(Command::Applications), false, _) => only((Of::Scope(None), NOT_READ, Data::Bytes(&bytes[..2]))),
                (_, _, Some(id)) => only((file(*id), NOT_READ, Data::Bytes(&bytes[..2]))),
                (_, _, None) => only((of, NOT_READ, Data::Bytes(&bytes[..2]))),
            },
        }
    }

    fn settings_line(&self, [bits, count]: [u8; 2], step: usize) -> Option<(Of, &'static str, Data<'a>)> {
        let (name, data) = match step {
            0 => (CHANGES, half(bits >> 4)),
            1..=4 => (SWITCHES[step - 1].0, Data::Switch(bits & SWITCHES[step - 1].1 != 0)),
            5 => (FLAGS, half(count >> 4)),
            6 => (MOST_KEYS, half(count)),
            _ => return None,
        };
        Some((Of::Scope(self.scope), name, data))
    }
}

fn number(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| u32::from_le_bytes(*bytes))
}

/// Reads a file of these cards. The lines have to come in the order in which both firmwares write them: one that is out of
/// its place stays there, or is passed over like one that nobody knows.
#[derive(Debug)]
pub struct Loading<'m> {
    talk: blocks::Loading,
    memory: Memory<'m>,
    /// Which application the lines are about.
    scope: Scope,
    /// What the last entry is, while a line can still make it longer.
    grows: Option<Kind>,
    /// The two bytes of the keys, and which of their lines came.
    settings: [u8; 2],
    has_settings: u8,
    /// How many applications there should be.
    count: Option<u32>,
    /// Which of the fields of a file are still to come.
    fields: u8,
}

/// The change key and the four switches, without which Momentum opens nothing.
const ALL_SETTINGS: u8 = 0x1F;

impl<'m> Loading<'m> {
    pub fn new(memory: Memory<'m>) -> Self {
        let talk = blocks::Loading::default();
        Self { talk, memory, scope: None, grows: None, settings: [0; 2], has_settings: 0, count: None, fields: 0 }
    }

    /// How the card talks. It is only known once the file was [over](Load::finish).
    pub fn talk(&self) -> Option<CardA> {
        self.talk.card()
    }

    pub fn memory(&self) -> &Memory<'m> {
        &self.memory
    }

    pub fn into_memory(self) -> Memory<'m> {
        self.memory
    }

    fn put(&mut self, kind: Kind, bytes: &[u8]) {
        self.memory.put(kind, bytes);
        self.grows = Some(kind);
    }

    /// Whether the card, or the application that the lines are about, has it already. The first line is the one that
    /// counts.
    fn has(&self, kind: Kind) -> bool {
        self.memory.now().find_kind(kind).is_some()
    }

    /// Takes a list that can come in several parts, when it is new.
    fn grow(&mut self, kind: Kind, part: &Part<'_>, value: Value<'_>, is_new: bool) -> Result<bool, Error> {
        if part.is_first && is_new {
            self.put(kind, &[]);
        } else if part.is_first || self.grows != Some(kind) {
            return Ok(false);
        }
        for byte in value.bytes() {
            self.memory.add(&[byte?]);
        }
        self.memory.keep();
        if part.is_last {
            self.grows = None;
        }
        Ok(true)
    }

    fn read_settings(&mut self, name: &str, value: Value<'_>) -> Result<bool, Error> {
        let half = |value: Value<'_>| match value.bytes().one()? {
            byte @ 0..=0x0F => Ok(byte),
            _ => Err(value.error(Fault::OutOfRange)),
        };
        if self.has(Kind::KeySettings) || self.memory.are_settings_locked() {
            return Ok(false);
        }
        match name {
            CHANGES => {
                self.settings = [half(value)? << 4, 0];
                self.has_settings = 1;
            }
            FLAGS => self.settings[1] = half(value)? << 4,
            MOST_KEYS => {
                self.settings[1] |= half(value)?;
                if core::mem::take(&mut self.has_settings) != ALL_SETTINGS {
                    return Ok(false);
                }
                if self.settings == [0, u8::from(self.scope.is_none())] {
                    self.memory.put_gap(Command::KeySettings, Reason::Refused(Status::NEEDS_KEY), None);
                } else {
                    let settings = self.settings;
                    self.put(Kind::KeySettings, &settings);
                }
            }
            _ => {
                let Some(at) = SWITCHES.iter().position(|switch| switch.0 == name) else { return Ok(false) };
                self.settings[0] |= if value.switches().one()? { SWITCHES[at].1 } else { 0 };
                self.has_settings |= 2 << at;
            }
        }
        Ok(true)
    }

    fn read_count(&mut self, value: Value<'_>) -> Result<bool, Error> {
        if self.count.is_some() || self.scope.is_some() {
            return Ok(false);
        }
        let count = value.numbers().one()?;
        self.count = Some(count);
        if count == 0 {
            let is_open = self.memory.now_keys().settings().is_some_and(|settings| settings.is_list_open());
            if is_open {
                self.put(Kind::ApplicationIds, &[]);
            } else {
                self.memory.put_gap(Command::Applications, Reason::Refused(Status::NEEDS_KEY), None);
            }
        }
        Ok(true)
    }

    /// An application without files has no line that says so. One whose files are not known does.
    fn leave(&mut self) {
        let is_gap = |(kind, bytes): (Kind, &[u8])| kind == Kind::Gap && bytes[0] == Command::Files as u8;
        let is_said = self.has(Kind::FileIds) || self.memory.now().any(is_gap);
        if self.scope.is_some() && self.has(Kind::KeySettings) && !is_said {
            self.put(Kind::FileIds, &[]);
        }
    }

    /// Goes to the application that a line is about. It has to be this one or the next one of the list.
    fn enter(&mut self, id: [u8; 3]) -> bool {
        if self.scope == Some(id) {
            return true;
        }
        let ids = self.memory.entries().find_kind(Kind::ApplicationIds).unwrap_or_default();
        let before = self.memory.applications().filter(|application| application.was_read()).count();
        let is_next = ids.as_chunks::<3>().0.get(before) == Some(&id);
        if is_next {
            self.leave();
            self.put(Kind::Application, &id);
            self.scope = Some(id);
        }
        is_next
    }

    fn has_empty_list(&self, id: [u8; 3]) -> bool {
        let application = self.memory.applications().find(|application| application.id == id);
        application.is_some_and(|application| application.has_empty_list())
    }

    /// Of the card itself, only the list can end this late.
    fn read_not_read(&mut self, value: Value<'_>, file: Option<u8>, is_of_card: bool) -> Result<bool, Error> {
        let [command, reason] = value.bytes().all()?;
        let Some(command) = Command::of(command) else { return Ok(false) };
        if is_of_card && command != Command::Applications {
            return Ok(false);
        }
        // The settings before this line were none, and this is why.
        let locked = [Command::KeySettings as u8, Status::NEEDS_KEY.0];
        if file.is_none()
            && matches!(command, Command::KeySettings | Command::Open)
            && self.memory.now().last() == Some((Kind::Gap, &locked[..]))
        {
            self.memory.change(0, &[command as u8, reason]);
            return Ok(true);
        }
        let is_known = |gap: &[u8]| gap[..2] == [command as u8, reason] && gap.get(2).copied() == file;
        if self.memory.now().any(|(kind, bytes)| kind == Kind::Gap && is_known(bytes)) {
            return Ok(false);
        }
        self.memory.put_gap(command, Reason::of(reason), file);
        Ok(true)
    }

    fn read_scoped(&mut self, name: &str, part: &Part<'_>, value: Value<'_>) -> Result<bool, Error> {
        if let Some(file) = name.strip_prefix(FILE) {
            let (id, name) = file.split_once(' ').unwrap_or((file, ""));
            if let Ok(id) = id.parse() {
                return self.read_file(id, name, part, value);
            }
        }
        if let Some(key) = name.strip_prefix("Key ").and_then(|key| key.strip_suffix(" Version")) {
            return self.read_version(key, value);
        }
        match name {
            FILES => self.grow(Kind::FileIds, part, value, !self.has(Kind::FileIds)),
            NOT_READ => self.read_not_read(value, None, false),
            _ => self.read_settings(name, value),
        }
    }

    fn read_version(&mut self, key: &str, value: Value<'_>) -> Result<bool, Error> {
        let Ok(key) = key.parse::<usize>() else { return Ok(false) };
        if key == 0 && !self.has(Kind::KeyVersions) {
            self.put(Kind::KeyVersions, &[]);
        }
        if self.grows != Some(Kind::KeyVersions) || self.memory.open().len() != key {
            return Ok(false);
        }
        self.memory.add(&[value.bytes().one()?]);
        self.memory.keep();
        Ok(true)
    }

    fn read_file(&mut self, id: u8, name: &str, part: &Part<'_>, value: Value<'_>) -> Result<bool, Error> {
        if name == NOT_READ {
            return self.read_not_read(value, Some(id), false);
        }
        if name.is_empty() || name == PART {
            let is_of_last = File::last(self.memory.now()).is_some_and(|file| file.id() == id && file.data().is_none());
            return self.grow(Kind::Data, part, value, is_of_last);
        }
        if name == FILE_KIND {
            if self.memory.files().any(|file| file.id() == id) {
                return Ok(false);
            }
            let kind = value.bytes().one()?;
            self.memory.begin(Kind::File);
            self.memory.add(&[id, kind]);
            self.grows = Some(Kind::File);
            return Ok(true);
        }
        let open = self.memory.open();
        if self.grows != Some(Kind::File) || open.first() != Some(&id) {
            return Ok(false);
        }
        match (name, open.len()) {
            (SHARING, 2) => self.memory.add(&[value.bytes().one()?]),
            (RIGHTS, 3) => {
                let rights = bytes::<MOST_RIGHTS>(value)?;
                if rights.is_empty() || !rights.len().is_multiple_of(2) {
                    return Err(value.error(Fault::TooFew));
                }
                let fields = fields(open[1]);
                self.memory.add(&[rights.len() as u8]);
                self.memory.add(&rights);
                for (_, _, form) in fields {
                    self.memory.add(if let Form::Number = form { &[0; 4] } else { &[0] });
                }
                self.fields = (1 << fields.len()) - 1;
                self.keep_file();
            }
            (_, 4..) => {
                let fields = fields(open[1]);
                let Some(index) = fields.iter().position(|field| field.0 == name) else { return Ok(false) };
                let (_, at, form) = fields[index];
                let start = 4 + usize::from(open[3]) + at;
                match form {
                    Form::Number => self.memory.change(start, &value.numbers::<u32>().one()?.to_le_bytes()),
                    Form::Byte => self.memory.change(start, &[value.bytes().one()?]),
                    Form::Switch => self.memory.change(start, &[value.switches().one()?.into()]),
                }
                self.fields &= !(1 << index);
                self.keep_file();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The settings of a file are only there when all of them are.
    fn keep_file(&mut self) {
        if self.fields == 0 {
            self.memory.keep();
            self.grows = None;
        }
    }
}

impl Load for Loading<'_> {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        self.memory.clear();
        (self.scope, self.grows, self.has_settings, self.count, self.fields) = (None, None, 0, None, 0);
        self.talk.open(head)
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        if self.talk.read(part)? {
            return Ok(true);
        }
        let Some(field) = part.field else { return Ok(false) };
        let (key, value) = (field.key, field.value);
        let is_ours = match key {
            COUNT => self.read_count(value)?,
            IDS => {
                self.grow(Kind::ApplicationIds, part, value, self.scope.is_none() && !self.has(Kind::ApplicationIds))?
            }
            _ => match (key.strip_prefix("PICC "), key.strip_prefix("Application ")) {
                (Some(VERSION), _) if self.has(Kind::Version) || self.scope.is_some() => false,
                (Some(FREE_MEMORY), _) if self.has(Kind::FreeMemory) || self.scope.is_some() => false,
                (Some(VERSION), _) => {
                    self.put(Kind::Version, &value.bytes().all::<{ crate::Version::SIZE }>()?);
                    true
                }
                (Some(FREE_MEMORY), _) => {
                    self.put(Kind::FreeMemory, &value.numbers::<u32>().one()?.to_le_bytes());
                    true
                }
                (Some(name), _) if self.scope.is_none() => self.read_scoped(name, part, value)?,
                (Some(NOT_READ), _) => self.read_not_read(value, None, true)?,
                (_, Some(rest)) => match rest.split_once(' ').and_then(|(id, name)| Some((scope(id)?, name))) {
                    Some((id, name)) if self.enter(id) => self.read_scoped(name, part, value)?,
                    // It was taken for one without files.
                    Some((id, FILES)) if self.has_empty_list(id) => return Err(value.error(Fault::Missing(FILES))),
                    _ => false,
                },
                _ => false,
            },
        };
        if self.memory.is_full() { Err(value.error(Fault::TooLong)) } else { Ok(is_ours) }
    }

    fn finish(&mut self) -> Result<(), Fault> {
        self.talk.finish()?;
        self.memory.undo();
        // One that ends with what was lost, or had no room, has no more to answer for.
        let last = self.memory.entries().last();
        let is_cut = matches!(last, Some((Kind::Gap, bytes)) if !matches!(Reason::of(bytes[1]), Reason::Refused(_)));
        if !is_cut {
            self.leave();
        }
        let ids = self.memory.entries().find_kind(Kind::ApplicationIds).unwrap_or_default().len();
        match ids.cmp(&(self.count.unwrap_or_default() as usize).saturating_mul(3)) {
            core::cmp::Ordering::Less => return Err(Fault::TooFew),
            core::cmp::Ordering::Greater => return Err(Fault::TooMany),
            core::cmp::Ordering::Equal if is_cut => return Ok(()),
            core::cmp::Ordering::Equal => {}
        }
        let missing = self.memory.first_missing().map(|missing| match missing {
            Command::Version => "PICC Version",
            Command::KeySettings | Command::Open => MOST_KEYS,
            Command::KeyVersion => "Key Version",
            Command::Applications => COUNT,
            Command::Files => FILES,
            _ => RIGHTS,
        });
        missing.map_or(Ok(()), |missing| Err(Fault::Missing(missing)))
    }
}

/// The number of an application, as it is in the first words of a line.
fn scope(id: &str) -> Option<[u8; 3]> {
    let mut scope = [0; 3];
    let pairs = id.as_bytes().as_chunks::<2>();
    if id.len() != 6 {
        return None;
    }
    for (place, pair) in scope.iter_mut().zip(pairs.0) {
        *place = oxiflipper_files::hex_byte(str::from_utf8(pair).ok()?).ok()?;
    }
    Some(scope)
}
