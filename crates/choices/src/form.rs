// SPDX-License-Identifier: GPL-3.0-only

//! How the settings lie in the store, in as few bytes as they can: after one byte for the form, a record for each that is
//! not as on a new device. A record is the number of its name, a byte that says what follows and how long it is, and the
//! value. So whoever does not know a name or a kind of value goes on with the next record.
//!
//! What was there before this form is a text with a line for each, and is still read.

use core::str;

use oxiflipper_design::Text;
use oxiflipper_files::Reader;
use oxiflipper_ports::Store;
use oxiflipper_ui::{
    App, Arrival, Settings, Shell,
    options::{Kind, LONGEST, Listed, Setting},
};

use crate::kept::Short;

/// The first byte. A text begins with a letter.
pub const FORM: u8 = 2;
/// The number of the name and the byte for the value.
pub const HEAD: usize = 4;
/// The name of a setting with that of its group, in bytes.
const NAME: usize = 48;
/// Whatever the byte before a value can say.
const LONGEST_VALUE: usize = 0x7f;

const OFF: u8 = 0x80;
const ON: u8 = 0x90;
const NUMBER: u8 = 0xa0;
const CHOICE: u8 = 0xb0;
const COLOR: u8 = 0xc0;

/// A name in three bytes. That no two of them have the same is known when it compiles: see [`longest`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Number(u32);

impl Number {
    pub const fn of(name: &str) -> Self {
        Self::from(Short::new().with(name.as_bytes()))
    }

    const fn of_setting(group: &str, key: &str) -> Self {
        Self::from(Short::new().with(group.as_bytes()).with(b".").with(key.as_bytes()))
    }

    const fn from(short: Short) -> Self {
        Self(short.sum() & 0xff_ffff)
    }

    pub const fn bytes(self) -> [u8; 3] {
        let [a, b, c, _] = self.0.to_le_bytes();
        [a, b, c]
    }
}

/// What a record has.
#[derive(Clone, Copy)]
pub enum Value<'a> {
    Switch(bool),
    Number(i32),
    /// By its key.
    Choice(Number),
    Color([u8; 3]),
    Text(&'a str),
}

impl<'a> Value<'a> {
    /// There is none for what a setting cannot be.
    fn of(setting: &Setting<'a>) -> Option<Self> {
        Some(match setting.kind {
            Kind::Switch => Self::Switch(setting.now == "on"),
            Kind::Choice(_) => Self::Choice(Number::of(setting.now)),
            Kind::Number { .. } => Self::Number(setting.now.parse().ok()?),
            Kind::Text { .. } => Self::Text(setting.now),
            Kind::Color => {
                let [_, red, green, blue] = u32::from_str_radix(setting.now.strip_prefix('#')?, 16).ok()?.to_be_bytes();
                Self::Color([red, green, blue])
            }
        })
    }

    pub fn write(self, name: Number, to: &mut Part<'_>) {
        let mut number = [0; 4];
        let (tag, bytes) = match self {
            Self::Switch(is_on) => (if is_on { ON } else { OFF }, &[][..]),
            Self::Number(value) => {
                number = value.to_le_bytes();
                (NUMBER, &number[..length_of(value)])
            }
            Self::Choice(key) => {
                number[..3].copy_from_slice(&key.bytes());
                (CHOICE, &number[..3])
            }
            Self::Color(color) => {
                number[..3].copy_from_slice(&color);
                (COLOR, &number[..3])
            }
            Self::Text(text) => (0, text.as_bytes()),
        };
        if bytes.len() <= LONGEST_VALUE {
            to.put(&name.bytes());
            to.put(&[tag | bytes.len() as u8]);
            to.put(bytes);
        }
    }

    fn read(tag: u8, bytes: &'a [u8]) -> Option<Self> {
        Some(match (tag & 0xf0, bytes) {
            _ if tag < OFF => Self::Text(str::from_utf8(bytes).ok()?),
            (OFF, []) => Self::Switch(false),
            (ON, []) => Self::Switch(true),
            (NUMBER, [.., last]) if bytes.len() <= 4 => {
                // The last bit is the sign, for all that is not there.
                let mut whole = [if *last < 0x80 { 0 } else { 0xff }; 4];
                whole[..bytes.len()].copy_from_slice(bytes);
                Self::Number(i32::from_le_bytes(whole))
            }
            (CHOICE, &[a, b, c]) => Self::Choice(Number(u32::from_le_bytes([a, b, c, 0]))),
            (COLOR, &[red, green, blue]) => Self::Color([red, green, blue]),
            _ => return None,
        })
    }

    /// As a setting of this kind says it.
    fn say(self, kind: Kind, give: &mut dyn FnMut(&str)) {
        match self {
            Self::Switch(is_on) => give(if is_on { "on" } else { "off" }),
            Self::Number(value) => give(Text::<12>::from_format(format_args!("{value}")).as_str()),
            Self::Choice(number) => {
                let Kind::Choice(choice) = kind else { return };
                let mut keys = (0..).map_while(choice).map(|(key, _)| key);
                keys.find(|key| Number::of(key) == number).into_iter().for_each(give);
            }
            Self::Color([red, green, blue]) => {
                give(Text::<7>::from_format(format_args!("#{red:02X}{green:02X}{blue:02X}")).as_str());
            }
            Self::Text(text) => give(text),
        }
    }
}

/// How many bytes say this number, with its sign.
const fn length_of(number: i32) -> usize {
    let bits = 33 - if number < 0 { !number } else { number }.leading_zeros();
    bits.div_ceil(8) as usize
}

/// The part of all bytes that there is room for now.
pub struct Part<'r> {
    room: &'r mut [u8],
    /// These were given before.
    skipped: usize,
    pub length: usize,
}

impl<'r> Part<'r> {
    pub const fn new(room: &'r mut [u8], from: usize) -> Self {
        Self { room, skipped: from, length: 0 }
    }

    pub fn put(&mut self, bytes: &[u8]) {
        let from = self.skipped.min(bytes.len());
        self.skipped -= from;
        let (left, room) = (&bytes[from..], &mut self.room[self.length..]);
        let count = left.len().min(room.len());
        room[..count].copy_from_slice(&left[..count]);
        self.length += count;
    }
}

/// One thing that is kept.
#[derive(Clone, Copy)]
pub enum Record<'a> {
    Now(Number, Value<'a>),
    /// A line of the text, by its whole name.
    Old(&'a str, &'a str),
}

/// Gives each record that makes sense.
pub fn each(store: &dyn Store, name: &str, give: &mut dyn FnMut(Record<'_>)) {
    let mut text = Reader::<256>::new();
    let mut records = Records { have: [0; HEAD + LONGEST_VALUE], length: 0 };
    let mut form = None;
    store.show(name, &mut |mut part| {
        if form.is_none() {
            form = part.first().copied();
            part = part.strip_prefix(&[FORM]).unwrap_or(part);
        }
        if form == Some(FORM) {
            return records.take(part, give);
        }
        while let Some(line) = text.next(&mut part) {
            if let Some(field) = line.field {
                field.value.text().into_iter().for_each(|value| give(Record::Old(field.key, value)));
            }
        }
    });
    if let Some(field) = text.finish().and_then(|line| line.field) {
        field.value.text().into_iter().for_each(|value| give(Record::Old(field.key, value)));
    }
}

/// What came of a record so far.
struct Records {
    have: [u8; HEAD + LONGEST_VALUE],
    length: usize,
}

impl Records {
    fn take(&mut self, bytes: &[u8], give: &mut dyn FnMut(Record<'_>)) {
        for byte in bytes {
            self.have[self.length] = *byte;
            self.length += 1;
            let Some((&[a, b, c, tag], value)) = self.have[..self.length].split_first_chunk() else { continue };
            if value.len() < usize::from(if tag < OFF { tag } else { tag & 0x0f }) {
                continue;
            }
            if let Some(value) = Value::read(tag, value) {
                give(Record::Now(Number(u32::from_le_bytes([a, b, c, 0])), value));
            }
            self.length = 0;
        }
    }
}

/// Writes each setting that is not as on a new device. A better first value in a later version so gets to whoever never
/// touched it.
pub fn write<A: App>(shell: &Shell<A>, to: &mut Part<'_>) {
    shell.each_setting(&mut |group, setting| {
        if setting.now != setting.first
            && let Some(value) = Value::of(setting)
        {
            value.write(Number::of_setting(group, setting.key), to);
        }
    });
}

/// Gives the shell what a record has for it.
pub fn bring_back<A: App>(shell: &mut Shell<A>, record: Record<'_>) {
    let (number, value) = match record {
        Record::Old(name, value) => return shell.bring_back(name, value),
        Record::Now(number, value) => (number, value),
    };
    let mut found = None;
    shell.each_setting(&mut |group, setting| {
        if Number::of_setting(group, setting.key) == number {
            found = Some((group, setting.key, setting.kind));
        }
    });
    if let Some((group, key, kind)) = found {
        let name = Text::<NAME>::from_format(format_args!("{group}.{key}"));
        value.say(kind, &mut |value| shell.bring_back(name.as_str(), value));
    }
}

/// How many settings there can be, for whoever compares their numbers.
const MOST: usize = 512;

/// The most bytes that all settings of the device and of these areas can take, with each changed to its longest value.
/// It does not compile when two names have one number, or when a question to the person has no room for a setting that only
/// they may change. `own` are the other names that are kept with them.
pub const fn longest<O: Listed>(own: &[&str]) -> usize {
    let mut numbers = [0; MOST];
    let mut count = 0;
    while count < own.len() {
        numbers[count] = Number::of(own[count]).0;
        count += 1;
    }
    let mut longest = 0;
    let groups = [<Settings as Listed>::GROUPS, O::GROUPS];
    let mut of = 0;
    while of < groups.len() {
        let mut group = 0;
        while group < groups[of].len() {
            let (name, settings) = (groups[of][group].name, groups[of][group].settings);
            let mut at = 0;
            while at < settings.len() {
                let Setting { key, kind, is_only_for_person, .. } = settings[at];
                assert!(name.len() + 1 + key.len() <= NAME, "a name is too long");
                let line = name.len() + key.len() + longest_value(kind) + ". \n".len();
                assert!(!is_only_for_person || line <= Arrival::LONGEST, "no question has room for it");
                numbers[count] = Number::of_setting(name, key).0;
                longest += HEAD + longest_value(kind);
                (count, at) = (count + 1, at + 1);
            }
            group += 1;
        }
        of += 1;
    }
    let mut at = 0;
    while at < count {
        let mut before = 0;
        while before < at {
            assert!(numbers[before] != numbers[at], "two names have the same number, so one needs another name");
            before += 1;
        }
        at += 1;
    }
    longest
}

const fn longest_value(kind: Kind) -> usize {
    const { assert!(LONGEST <= LONGEST_VALUE, "a record cannot say how long a text is") };
    match kind {
        Kind::Switch => 0,
        Kind::Choice(_) | Kind::Color => 3,
        Kind::Number { least, most, .. } => {
            let (least, most) = (length_of(least), length_of(most));
            if least > most { least } else { most }
        }
        Kind::Text { most, .. } => most,
    }
}
