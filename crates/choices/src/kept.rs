// SPDX-License-Identifier: GPL-3.0-only

//! The text in the store. It has the settings, and a few lines of our own whose names have no group, so that none of them
//! can be a setting. They are in the same text because what was taken and that it was taken are kept at once or not at all.

use core::str;

use oxiflipper_design::Text;
use oxiflipper_files::{Data, Field, Line, Reader, Writer, header, parts};
use oxiflipper_ports::{Store, Unkept};

use crate::{Shared, Which};

/// The name of the text in the store.
pub const NAME: &str = "settings";

/// What the store gets after the person took all settings back. Otherwise the old ones of a card would come again.
pub const AFTER_RESET: &[u8] = b"Filetype: Oxiflipper settings\nVersion: 1\nold_settings: 00000000\n";

const KIND: &str = "Oxiflipper settings";
/// Room for a line with its end, also for the longest of the shell.
const LINE: usize = 160;
/// No card can have more of those that only the person may change.
const ASKS: usize = 8;
const OLD: &str = "old_settings";
const ASK: &str = "asks";

/// A setting with its value: "lock.usb on".
type Ask = Text<56>;

/// The lines of our own.
pub struct Kept {
    /// The files of old settings that were taken over, in short.
    pub old: Option<u32>,
    /// What each file of both firmwares was when both sides were the same, in short.
    shared: [Option<u32>; Which::ALL.len()],
    asks: [Option<Ask>; ASKS],
}

impl Kept {
    pub const fn new() -> Self {
        Self { old: None, shared: [None; Which::ALL.len()], asks: [const { None }; ASKS] }
    }

    pub fn shared(&self, which: Which) -> Option<u32> {
        self.shared[which as usize]
    }

    pub fn set_shared(&mut self, both: &Shared) {
        self.shared[both.which() as usize] = Some(both.in_short());
    }

    /// It takes the place of an older one about the same setting.
    pub fn ask(&mut self, name: &str, value: &str) {
        let mut ask = Ask::default();
        let is_whole = core::fmt::Write::write_fmt(&mut ask, format_args!("{name} {value}")).is_ok();
        let same = self.asks().position(|(asked, _)| asked == name);
        let place = same.or_else(|| self.asks.iter().position(Option::is_none));
        if let Some(place) = place.filter(|_| is_whole) {
            self.asks[place] = Some(ask);
        }
    }

    pub fn asks(&self) -> impl Iterator<Item = (&str, &str)> {
        self.asks.iter().flatten().filter_map(|ask| ask.as_str().split_once(' '))
    }

    pub fn forget_asks(&mut self) {
        self.asks = [const { None }; ASKS];
    }

    /// Takes a line of our own, and leaves the others.
    pub fn take(&mut self, field: &Field<'_>) {
        let Ok(value) = field.value.text() else { return };
        let number = || u32::from_str_radix(value, 16).ok();
        if field.key == OLD {
            self.old = number();
        } else if field.key == ASK {
            if let Some((name, value)) = value.split_once(' ') {
                self.ask(name, value);
            }
        } else if let Some(which) = Which::ALL.into_iter().find(|which| which.key() == field.key) {
            self.shared[which as usize] = number();
        }
    }

    /// The line at this place, and none after the last.
    fn line(&self, at: usize) -> Option<Text<LINE>> {
        let number = |(key, number): (&str, u32)| Text::from_format(format_args!("{key}: {number:08x}\n"));
        let old = self.old.map(|old| (OLD, old));
        let shared = Which::ALL.into_iter().filter_map(|which| Some((which.key(), self.shared(which)?)));
        let asks = self.asks().map(|(name, value)| Text::from_format(format_args!("{ASK}: {name} {value}\n")));
        old.into_iter().chain(shared).map(number).chain(asks).nth(at)
    }
}

/// Gives each line of the text.
pub fn show(store: &dyn Store, give: &mut dyn FnMut(&Field<'_>)) {
    let mut reader = Reader::<256>::new();
    store.show(NAME, &mut |mut text| {
        while let Some(part) = reader.next(&mut text) {
            part.field.iter().for_each(&mut *give);
        }
    });
    if let Some(field) = reader.finish().and_then(|part| part.field) {
        give(&field);
    }
}

/// Keeps all of it. `setting` gives the line of the shell at a place, and none after the last.
pub fn keep<const ROOM: usize>(
    store: &dyn Store,
    kept: &Kept,
    setting: &dyn Fn(usize) -> Option<Text<ROOM>>,
) -> Result<(), Unkept> {
    const { assert!(ROOM <= LINE, "a line of the shell does not fit") };
    let head = {
        let mut bytes = [0; LINE];
        let length = Writer::new(header(KIND, 1)).fill(&mut bytes);
        Text::<LINE>::of(str::from_utf8(&bytes[..length]).unwrap_or_default())
    };
    let own = (0..).map_while(|at| kept.line(at));
    let settings = (0..).map_while(|at| Some(Text::of(setting(at)?.as_str())));
    let mut lines = [head].into_iter().chain(own).chain(settings);
    let (mut line, mut given) = (Text::default(), 0);
    store.keep(NAME, &mut |room| {
        let mut length = 0;
        while length < room.len() {
            if given == line.as_str().len() {
                let Some(next) = lines.next() else { break };
                (line, given) = (next, 0);
            }
            let left = &line.as_str().as_bytes()[given..];
            let count = left.len().min(room.len() - length);
            room[length..length + count].copy_from_slice(&left[..count]);
            (length, given) = (length + count, given + count);
        }
        length
    })
}

/// Gives a setting as a line of the text has it, because the shell takes nothing else.
pub fn field(name: &str, value: &str, give: &mut dyn FnMut(&Field<'_>)) {
    let mut bytes = [0; LINE];
    let length = Writer::new([Line::Field(name, Data::Text(value))]).fill(&mut bytes);
    let _ = parts(&bytes[..length], |part| {
        part.field.iter().for_each(&mut *give);
        Ok::<_, ()>(())
    });
}

/// Many bytes as one number, which is another one when they are. It is FNV-1a.
#[derive(Clone, Copy)]
pub struct Short(u32);

impl Short {
    pub const fn new() -> Self {
        Self(0x811c_9dc5)
    }

    pub fn add(&mut self, bytes: &[u8]) {
        self.0 = bytes.iter().fold(self.0, |sum, byte| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193));
    }

    pub fn with(mut self, bytes: &[u8]) -> Self {
        self.add(bytes);
        self
    }

    pub const fn sum(self) -> u32 {
        self.0
    }
}
