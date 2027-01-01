// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;
use core::str::FromStr;

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, List, Next, Page, Wrong};

use crate::{
    Moment,
    kept::{Name, Text},
};

/// How often it looks for news that nobody can wake it for. An answer of a card comes within a few milliseconds.
const LOOK_EVERY: u64 = 10;
/// With its check, a frame has 256 bytes.
const LONGEST_FRAME: usize = 254;
/// All of the payloads of one line, each with its length before it.
const PAYLOADS: usize = 512;
const PAGE: usize = 4;

/// The antenna for cards of 13.56 MHz, and the files with them. What is only asked for by commands that an antenna is not
/// there for, it does not have to answer.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Nfc {
    /// Whether an app has the antenna.
    fn is_busy(&self) -> bool;
    /// Ends what it did, and starts this. [`Work::Exchange`] and [`Work::Send`] go on with the card that the last one of
    /// the same kind left there.
    async fn start(&mut self, work: Work<'_>);
    /// How the work ended, when it did. [`Work::Field`] and [`Work::Emulate`] never do. Of [`Work::Save`] and
    /// [`Work::Open`] nobody asks for the trouble, only whether there was any.
    fn ended(&mut self) -> Option<Result<(), CardTrouble>>;
    /// Why the work did not end yet, for a command that waits no longer.
    fn why_late(&self) -> CardTrouble;
    /// Ends all of it, and the field goes off.
    async fn stop(&mut self);

    /// By number, what [`Work::Scan`] found, the one that says the most first. It is known until other work starts, or
    /// [`Nfc::stop`].
    fn found(&self, number: usize) -> Option<Kind>;
    fn answer(&self) -> Answer<'_> {
        Answer { card: None, check: None, bytes: &[] }
    }
    /// What [`Work::ReadPage`] read.
    fn page(&self) -> [u8; PAGE] {
        [0; PAGE]
    }
    /// What [`Work::ReadUltralight`] read.
    fn ultralight(&self) -> Option<Ultralight<'_>> {
        None
    }
    /// Who makes the chips with this number, by the list on the card. Says how long the name is.
    async fn maker(&mut self, _: u8, _: &mut [u8]) -> Option<usize> {
        None
    }

    fn time(&self) -> Moment;
    async fn place(&mut self, _: &str) -> Place {
        Place::NoFolder
    }
    /// What [`Work::Open`] found.
    fn opened(&self) -> Result<Kind, NotLoaded> {
        Err(NotLoaded::NoFile)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work<'a> {
    /// Only the field, for a person who measures it.
    Field,
    /// Looks for cards until one is there.
    Scan,
    /// Looks once if there is a card of this kind.
    Detect(Protocol),
    Exchange(Exchange<'a>),
    /// To the card of this kind, which is chosen when it was not yet.
    Send(Protocol, &'a [u8]),
    ReadPage(u16),
    WritePage(u16, [u8; PAGE]),
    ReadUltralight,
    Dump(Kind, Option<CardKey>),
    /// Writes what [`Work::Dump`] read to this file.
    Save(&'a str),
    /// Gets the card of this file ready for [`Work::Emulate`].
    Open(&'a str),
    Emulate(&'a str),
}

/// Bytes as they are, for a card that nobody spoke to yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exchange<'a> {
    pub technology: Technology,
    /// Choose the card first, and say which one it is.
    pub selects: bool,
    /// Put the check of this technology after the bytes.
    pub adds_check: bool,
    /// How long to wait for the answer, in waves of the field. `None` is as long as this technology says.
    pub waits: Option<u32>,
    pub bytes: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Technology {
    A,
    B,
    V,
    F,
}

/// What payloads can be sent over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Iso14443_4a,
    Iso14443_4b,
    Iso15693_3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Iso14443_3a,
    Iso14443_3b,
    Iso14443_4a,
    Iso14443_4b,
    Iso15693_3,
    Felica,
    Ultralight,
    Desfire,
    Slix,
    St25tb,
    Ntag4xx,
    Type4,
    Emv,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Iso14443_3a => "Iso14443-3a",
            Self::Iso14443_3b => "Iso14443-3b",
            Self::Iso14443_4a => "Iso14443-4a",
            Self::Iso14443_4b => "Iso14443-4b",
            Self::Iso15693_3 => "Iso15693-3",
            Self::Felica => "FeliCa",
            Self::Ultralight => "Mifare Ultralight",
            Self::Desfire => "Mifare DESFire",
            Self::Slix => "Slix",
            Self::St25tb => "St25tb",
            Self::Ntag4xx => "NTAG 4xx",
            Self::Type4 => "Type 4 Tag",
            Self::Emv => "EMV",
        }
    }

    /// What it is made on.
    fn below(self) -> Option<Self> {
        match self {
            Self::Iso14443_4a | Self::Ultralight => Some(Self::Iso14443_3a),
            Self::Iso14443_4b => Some(Self::Iso14443_3b),
            Self::Desfire | Self::Ntag4xx | Self::Type4 | Self::Emv => Some(Self::Iso14443_4a),
            Self::Slix => Some(Self::Iso15693_3),
            Self::Iso14443_3a | Self::Iso14443_3b | Self::Iso15693_3 | Self::Felica | Self::St25tb => None,
        }
    }

    fn can_emulate(self) -> bool {
        !matches!(self, Self::Iso14443_3b | Self::Iso14443_4b | Self::Desfire | Self::St25tb | Self::Emv)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardTrouble {
    NotPresent,
    /// It wants a password, or another one.
    Refused,
    Timeout,
    WrongCheck,
    Protocol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer<'a> {
    /// The card, when it was chosen for this.
    pub card: Option<Chosen>,
    /// The check that went out after the bytes.
    pub check: Option<[u8; 2]>,
    pub bytes: &'a [u8],
}

/// What a card says when it is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    A { uid: [u8; 10], uid_size: usize, atqa: [u8; 2], sak: u8 },
    B { uid: [u8; 4], bit_rate: u8, protocol: u8, max_frame: u8, options: u8, application: u8, wait: u8 },
    V { uid: [u8; 8] },
    F { idm: [u8; 8], pmm: [u8; 8] },
}

/// A card of this family with all that could be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ultralight<'a> {
    pub name: &'a str,
    pub uid: &'a [u8],
    pub atqa: [u8; 2],
    pub sak: u8,
    /// The first ones.
    pub pages: [[u8; PAGE]; 4],
    /// How many were read, and how many there are.
    pub read: u16,
    pub page_count: u16,
    pub counters: [Counter; 3],
    pub has_counters: Counters,
    pub signature: Option<&'a [u8; 32]>,
    pub version: Option<[u8; 8]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    pub count: u32,
    /// Whether the last change of it came to its end, from a chip that says so.
    pub tearing: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counters {
    None,
    /// Only the last of the three.
    One,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKey {
    Password([u8; 4]),
    Des([u8; 16]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Free,
    NoFolder,
    Taken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotLoaded {
    NoFile,
    /// It has no card, or one that this firmware does not know.
    BadFile,
}

/// What stands before the prompt.
const SHELL: &str = "[\x1b[32mnfc\x1b[0m]";
const GREETING: &str = concat!(
    "\x1b[94m\r\n",
    "                                     0000      \r\n",
    "                                     0000      \r\n",
    "                             000      0000     \r\n",
    "                             0000     00000    \r\n",
    "                    000      00000     0000    \r\n",
    "     0              0000      0000     00000   \r\n",
    "   000000           0000      00000     0000   \r\n",
    "   00000000          0000      0000     0000   \r\n",
    "   0000000000        0000      00000    0000   \r\n",
    "   0000 00000000     00000     00000    0000   \r\n",
    "   0000    0000000   00000     00000    0000   \r\n",
    "   0000      000000000000      0000     0000   \r\n",
    "   00000        000000000     00000     0000   \r\n",
    "     00           000000      0000     00000   \r\n",
    "                     00      00000     0000    \r\n",
    "                             0000     00000    \r\n",
    "                             000      0000     \r\n",
    "                                     0000      \r\n",
    "                                     0005      \r\n",
    "\r\n\x1b[97mWelcome to NFC Command Line Interface!\r\n",
    "Run `help` or `?` to list available commands\r\n\x1b[0m",
);
pub const LIST: List = List::These(&[
    Command::new("nfc", "", "Opens the command line for cards of 13.56 MHz").opens(SHELL, GREETING),
    Command::new("apdu", "[-p <protocol>] -d <payloads>", "Sends payloads to a card, and shows its answers")
        .within(SHELL),
    Command::new("dump", "[-p <protocol>] [-k <key>] [-f <file>] [-t <ms>]", "Reads a card into a file").within(SHELL),
    Command::new("emulate", "-f <file>", "Acts as the card in a file").within(SHELL),
    Command::new("field", "", "Has the field on until Ctrl+C").within(SHELL),
    Command::new("mfu", "<rdbl | info | wrbl> <args>", "Reads and writes Mifare Ultralight cards")
        .words(&["info", "rdbl", "wrbl"])
        .within(SHELL),
    Command::new("raw", "-p <protocol> -d <bytes> [-t <waves>] [-k] [-c] [-s]", "Sends bytes, and shows the answer")
        .within(SHELL),
    Command::new("scanner", "[-t]", "Says what kind of card is there").within(SHELL),
]);
const BUSY: Wrong = Wrong::Say("\x1b[33mNFC app is running, unable to run NFC CLI at the same time!\r\n\x1b[0m");

/// What a command does, with the keys that it takes.
#[derive(Debug)]
pub struct Action {
    name: &'static str,
    about: &'static str,
    keys: &'static [Key],
}

#[derive(Debug)]
struct Key {
    letter: &'static str,
    word: Option<&'static str>,
    about: &'static str,
    is_needed: bool,
    takes: Takes,
}

/// What is typed after a key, and whether that is right.
#[derive(Debug)]
enum Takes {
    Nothing,
    Word(fn(&str) -> bool),
    /// All words up to the next key.
    Words(fn(&str) -> Result<(), Why>),
}

const APDU: Action = Action {
    name: "apdu",
    about: "Send APDU data to iso14443_4a, iso14443_4b or iso15693_3",
    keys: &[
        Key {
            letter: "p",
            word: Some("protocol"),
            about: "set protocol (4a, 4b, 15) directly, otherwise autodetected",
            is_needed: false,
            takes: Takes::Word(|text| one_of(&PROTOCOLS, text).is_some()),
        },
        Key {
            letter: "d",
            word: Some("data"),
            about: "apdu payloads in format p1 p2 p3",
            is_needed: true,
            takes: Takes::Words(|text| payloads(text).map(|_| ())),
        },
    ],
};
const DUMP: Action = Action {
    name: "dump",
    about: "Dump tag to .nfc file",
    keys: &[
        Key {
            letter: "k",
            word: Some("key"),
            about: "key to path auth in protocols which requires it",
            is_needed: false,
            takes: Takes::Word(|text| card_key(text).is_some()),
        },
        Key {
            letter: "p",
            word: Some("protocol"),
            about: "desired protocol",
            is_needed: false,
            takes: Takes::Word(|text| one_of(&KINDS, text).is_some()),
        },
        FILE_KEY,
        Key {
            letter: "t",
            word: Some("timeout"),
            about: "timeout value in milliseconds",
            is_needed: false,
            takes: Takes::Word(|text| number::<u32>(text).is_some()),
        },
    ],
};
const EMULATE: Action =
    Action { name: "emulate", about: "Emulate .nfc file content", keys: &[Key { is_needed: true, ..FILE_KEY }] };
const FILE_KEY: Key = Key {
    letter: "f",
    word: Some("file"),
    about: "path to new file",
    is_needed: false,
    takes: Takes::Word(|text| Name::of(text).is_ok()),
};
const RAW: Action = Action {
    name: "raw",
    about: "Sends raw bytes using different protocols",
    keys: &[
        Key {
            letter: "t",
            word: None,
            about: "timeout in fc",
            is_needed: false,
            takes: Takes::Word(|text| number::<u32>(text).is_some()),
        },
        switch("k", None, "keep signal field ON after receive"),
        switch("c", None, "calculate and append CRC"),
        switch("s", None, "Select on FieldOn"),
        Key {
            letter: "p",
            word: Some("protocol"),
            about: "desired protocol. Possible values: 14a, iso14a, 14b, iso14b, 15, felica",
            is_needed: true,
            takes: Takes::Word(|text| one_of(&TECHNOLOGIES, text).is_some()),
        },
        Key {
            letter: "d",
            word: Some("data"),
            about: "Raw bytes to send in HEX format",
            is_needed: true,
            takes: Takes::Word(|text| frame(text).is_some()),
        },
    ],
};
const SCANNER: Action = Action {
    name: "scanner",
    about: "Detect tag type",
    keys: &[switch("t", Some("tree"), "displays protocol hierarchy for each detected protocol")],
};
const BLOCK_KEY: Key = Key {
    letter: "b",
    word: Some("block"),
    about: "desired block number",
    is_needed: true,
    takes: Takes::Word(|text| number::<u16>(text).is_some()),
};
const READ_BLOCK: Action = Action { name: "rdbl", about: "Read block from ultralight card", keys: &[BLOCK_KEY] };
const INFO: Action = Action { name: "info", about: "Get basic information about the card", keys: &[] };
const WRITE_BLOCK: Action = Action {
    name: "wrbl",
    about: "Write block to ultralight card",
    keys: &[
        BLOCK_KEY,
        Key {
            letter: "d",
            word: Some("data"),
            about: "new data for block",
            is_needed: true,
            takes: Takes::Word(|text| bytes::<PAGE>(text).is_some()),
        },
    ],
};
static ULTRALIGHT_ACTIONS: [&Action; 3] = [&READ_BLOCK, &INFO, &WRITE_BLOCK];
/// The most keys that an action has.
const MOST_KEYS: usize = 6;

const fn switch(letter: &'static str, word: Option<&'static str>, about: &'static str) -> Key {
    Key { letter, word, about, is_needed: false, takes: Takes::Nothing }
}

const TECHNOLOGIES: [(&str, Technology); 6] = [
    ("14a", Technology::A),
    ("iso14a", Technology::A),
    ("14b", Technology::B),
    ("iso14b", Technology::B),
    ("15", Technology::V),
    ("felica", Technology::F),
];
const PROTOCOLS: [(&str, Protocol); 3] =
    [("4a", Protocol::Iso14443_4a), ("4b", Protocol::Iso14443_4b), ("15", Protocol::Iso15693_3)];
const PROTOCOL_NAMES: [&str; 3] = ["Iso14443_4a", "Iso14443_4b", "Iso15693_3"];
const KINDS: [(&str, Kind); 13] = [
    ("14_3a", Kind::Iso14443_3a),
    ("14_3b", Kind::Iso14443_3b),
    ("14_4a", Kind::Iso14443_4a),
    ("14_4b", Kind::Iso14443_4b),
    ("15", Kind::Iso15693_3),
    ("felica", Kind::Felica),
    ("mfu", Kind::Ultralight),
    ("des", Kind::Desfire),
    ("slix", Kind::Slix),
    ("st25", Kind::St25tb),
    ("ntag4", Kind::Ntag4xx),
    ("type4", Kind::Type4),
    ("emv", Kind::Emv),
];

fn one_of<T: Copy>(choices: &[(&str, T)], text: &str) -> Option<T> {
    Arguments::new(text).exactly(choices)
}

fn number<T: TryFrom<u32> + FromStr>(text: &str) -> Option<T> {
    Arguments::new(text).number().and_then(|number| number.try_into().ok())
}

fn bytes<const SIZE: usize>(text: &str) -> Option<[u8; SIZE]> {
    let mut bytes = [0; SIZE];
    Arguments::new(text).bytes(&mut bytes).map(|()| bytes)
}

fn card_key(text: &str) -> Option<CardKey> {
    bytes(text).map(CardKey::Password).or_else(|| bytes(text).map(CardKey::Des))
}

/// Puts the bytes of a word after what is there.
fn push_word<const ROOM: usize>(word: &str, into: &mut Text<ROOM>) -> Option<()> {
    let digits = word.as_bytes();
    let (pairs, []) = digits.as_chunks() else { return None };
    for pair in pairs {
        let [high, low] = pair.map(|digit| char::from(digit).to_digit(16));
        into.push((high? << 4 | low?) as u8).then_some(())?;
    }
    Some(())
}

fn frame(text: &str) -> Option<Text<LONGEST_FRAME>> {
    let mut frame = Text::EMPTY;
    push_word(text, &mut frame)?;
    Some(frame)
}

fn payloads(text: &str) -> Result<Text<PAYLOADS>, Why> {
    let words = || {
        let mut words = Arguments::new(text);
        core::iter::from_fn(move || words.word())
    };
    let is_hex = |word: &str| word.len().is_multiple_of(2) && word.bytes().all(|digit| digit.is_ascii_hexdigit());
    if words().next().is_none() || !words().all(is_hex) {
        return Err(Why::BadValue);
    }
    let mut payloads = Text::EMPTY;
    for word in words() {
        let size = u8::try_from(word.len() / 2).map_err(|_| Why::TooLong)?;
        payloads.push(size).then_some(()).ok_or(Why::TooLong)?;
        push_word(word, &mut payloads).ok_or(Why::TooLong)?;
    }
    Ok(payloads)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Nothing is wrong. They want to know what there is.
    Help,
    NoAction,
    UnknownKey,
    NotInGroup,
    Twice,
    NoValue,
    BadValue,
    /// There is no room for all of it.
    TooLong,
    KeysMissing,
}

/// What is wrong with a line: the key, and what came after it.
struct Fault<'a> {
    why: Why,
    key: &'a str,
    value: &'a str,
}

impl Action {
    /// What was typed for each of the keys, which is right. A key that takes nothing has an empty text.
    fn read<'a>(&self, arguments: &mut Arguments<'a>) -> Result<[Option<&'a str>; MOST_KEYS], Fault<'a>> {
        let mut found = [None; MOST_KEYS];
        while let Some(word) = arguments.word() {
            let keys = word.trim_matches('-');
            if word.len() > 2 && word.starts_with('-') && !word.starts_with("--") {
                for (at, letter) in keys.char_indices() {
                    self.read_key(&keys[at..at + letter.len_utf8()], None, &mut found)?;
                }
            } else if word.len() > 1 && word.starts_with('-') {
                self.read_key(keys, Some(arguments), &mut found)?;
            } else {
                return Err(Fault { why: Why::UnknownKey, key: keys, value: "" });
            }
        }
        if self.keys.iter().zip(&found).any(|(key, value)| key.is_needed && value.is_none()) {
            return Err(Fault { why: Why::KeysMissing, key: "", value: "" });
        }
        Ok(found)
    }

    /// A key in a group has no arguments, because nobody could say whose they are.
    fn read_key<'a>(
        &self,
        name: &'a str,
        arguments: Option<&mut Arguments<'a>>,
        found: &mut [Option<&'a str>; MOST_KEYS],
    ) -> Result<(), Fault<'a>> {
        let fault = |why, value| Err(Fault { why, key: name, value });
        let is_it = |key: &Key| if name.len() > 1 { key.word == Some(name) } else { key.letter == name };
        let Some(at) = self.keys.iter().position(is_it) else {
            return fault(if name == "h" { Why::Help } else { Why::UnknownKey }, "");
        };
        let right = |is_right: bool| if is_right { Ok(()) } else { Err(Why::BadValue) };
        let (value, checked) = match (&self.keys[at].takes, arguments) {
            (Takes::Word(_) | Takes::Words(_), None) => return fault(Why::NotInGroup, ""),
            _ if found[at].is_some() => return fault(Why::Twice, ""),
            (Takes::Nothing, _) => ("", Ok(())),
            (Takes::Word(is_right), Some(arguments)) => match arguments.word() {
                Some(value) => (value, right(is_right(value))),
                None => return fault(Why::NoValue, ""),
            },
            (Takes::Words(check), Some(arguments)) => {
                let rest = arguments.rest();
                let (value, rest) = rest.split_at(rest.find('-').unwrap_or(rest.len()));
                *arguments = Arguments::new(rest);
                (value, check(value))
            }
        };
        found[at] = Some(value);
        checked.or_else(|why| fault(why, value))
    }

    fn say_help(&self, page: &mut Page<'_>) {
        page.text(self.name).text(" - ").text(self.about).text("\r\n\n");
        if self.keys.is_empty() {
            return;
        }
        page.text("\x1b[92mKeys \x1b[38;2;255;130;0m(required) \x1b[0m(optional):\r\n");
        for key in self.keys {
            page.text(if key.is_needed { "\x1b[38;2;255;130;0m" } else { "\x1b[0m" });
            page.text("-").text(key.letter);
            let mut width = 2;
            if let Some(word) = key.word {
                page.text(", --").text(word);
                width += 4 + word.len();
            }
            page.text("\x1b[0m\x1b[").number(20_usize.saturating_sub(width) as u64).text("C");
            page.text(key.about).text("\r\n");
        }
    }
}

/// The command line that `nfc` opens.
pub struct NfcCommands<N, H = All> {
    nfc: N,
    has: PhantomData<H>,
}

/// Which of the commands are there. What only the others do stays out of a program that has a part of them.
pub trait Has {
    /// `scanner`.
    const SCANS: bool = false;
    /// `field`, `raw` and `apdu`.
    const TALKS: bool = false;
    /// `mfu`.
    const PAGES: bool = false;
    /// `dump` and `emulate`.
    const FILES: bool = false;
}

pub struct All;
impl Has for All {
    const SCANS: bool = true;
    const TALKS: bool = true;
    const PAGES: bool = true;
    const FILES: bool = true;
}

pub struct Scans;
impl Has for Scans {
    const SCANS: bool = true;
}

pub struct Talks;
impl Has for Talks {
    const TALKS: bool = true;
}

pub struct Pages;
impl Has for Pages {
    const PAGES: bool = true;
}

pub struct WithFiles;
impl Has for WithFiles {
    const FILES: bool = true;
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run {
    Fails {
        /// `None` when it is what they wanted to do that is not there.
        action: Option<&'static Action>,
        why: Why,
        key: Text<64>,
        value: Name,
    },
    Field {
        is_on: bool,
    },
    Scan {
        as_tree: bool,
        is_on: bool,
    },
    Emulate {
        path: Name,
        step: Acting,
    },
    Page {
        number: u16,
        /// To write.
        bytes: Option<[u8; PAGE]>,
        is_on: bool,
    },
    Info(Part),
    Dump {
        path: Name,
        kind: Option<Kind>,
        key: Option<CardKey>,
        timeout: u32,
        step: Dumping,
    },
    Raw {
        technology: Technology,
        selects: bool,
        adds_check: bool,
        waits: Option<u32>,
        keeps: bool,
        bytes: Text<LONGEST_FRAME>,
        step: Talk,
    },
    Apdu {
        protocol: Option<Protocol>,
        /// How many of the protocols were looked for.
        tried: usize,
        payloads: Text<PAYLOADS>,
        /// Where the next one starts.
        at: usize,
        step: Talk,
    },
}

/// What is said next about a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Begins,
    Waits,
    Counters,
    Signature,
    Version,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dumping {
    Begins,
    Scans { until: u64 },
    Found,
    Reads { until: u64 },
    Saves,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acting {
    Begins,
    Opens,
    Acts,
}

impl Run {
    /// When it gives up with a card that did not come, or is not done yet.
    pub const fn until(&self) -> Option<u64> {
        match self {
            Self::Dump { step: Dumping::Scans { until } | Dumping::Reads { until }, .. } => Some(*until),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Talk {
    Begins,
    /// Only `apdu`, for the card to say what it is.
    Detects,
    Waits,
    /// What went out is on the display, and what came is not yet.
    Received,
}

fn say_spaced(bytes: &[u8], page: &mut Page<'_>) {
    for byte in bytes {
        page.hex(&[*byte]).text(" ");
    }
}

fn say_red(before: &str, text: &str, after: &str, page: &mut Page<'_>) {
    page.text("\x1b[31m").text(before).text(text).text(after).text("\x1b[0m");
}

fn trouble_of_exchange(trouble: CardTrouble) -> &'static str {
    match trouble {
        CardTrouble::NotPresent => "No card",
        CardTrouble::Timeout => "Timeout",
        CardTrouble::WrongCheck => "Wrong CRC",
        CardTrouble::Refused | CardTrouble::Protocol => "Internal protocol",
    }
}

fn trouble_of_ultralight(trouble: CardTrouble) -> &'static str {
    match trouble {
        CardTrouble::NotPresent => "Card not present",
        CardTrouble::Refused => "Auth failed",
        CardTrouble::Timeout => "Timeout",
        CardTrouble::WrongCheck | CardTrouble::Protocol => "Protocol failure",
    }
}

fn trouble_of_dump(trouble: CardTrouble) -> &'static str {
    match trouble {
        CardTrouble::NotPresent => "card not present",
        CardTrouble::Refused => "authentication failed",
        CardTrouble::Timeout => "timeout",
        CardTrouble::WrongCheck | CardTrouble::Protocol => "failed to read",
    }
}

fn say_chosen(card: Chosen, page: &mut Page<'_>) {
    match card {
        Chosen::A { uid, uid_size, atqa, sak } => {
            page.text("UID: ");
            say_spaced(uid.get(..uid_size).unwrap_or(&uid), page);
            page.text(" ATQA: ").hex(&atqa).text(" SAK: ").hex(&[sak]);
        }
        Chosen::B { uid, bit_rate, protocol, max_frame, options, application, wait } => {
            page.text("UID: ");
            say_spaced(&uid, page);
            for (name, number) in [
                (" BitRate: ", bit_rate),
                (", Protocol: ", protocol),
                (", Max Frame Size: ", max_frame),
                (", Fo: ", options),
                (", Adc: ", application),
                (", Fwi: ", wait),
            ] {
                page.text(name).number(number.into());
            }
        }
        Chosen::V { uid } => {
            page.text("UID: ");
            say_spaced(&uid, page);
        }
        Chosen::F { idm, pmm } => {
            page.text("IDm: ");
            say_spaced(&idm, page);
            page.text(" PMm: ");
            say_spaced(&pmm, page);
        }
    }
    page.text("\r\n");
}

/// The bytes in the middle of the first pages say how messages are kept.
fn say_container(container: [u8; PAGE], page: &mut Page<'_>) {
    let [magic, version, size, access] = container;
    if magic != 0xe1 {
        return;
    }
    page.text("\x1b[32m\r\n\tNDEF Message\r\n\x1b[0mCapability container: ");
    say_spaced(&container, page);
    page.text("\r\nMagic number: ").hex(&[magic]);
    page.text("\r\nVersion ").number((version >> 4).into()).text(".").number((version & 15).into());
    page.text("\r\nSize: [").hex(&[size]).text("] - ").number(u64::from(size) * 8).text(" bytes\r\n");
    for (name, value, denied) in
        [("Access read: [", access >> 4, "RFU"), ("\r\nAccess write: [", access & 15, "no access granted at all")]
    {
        page.text(name).hex(&[value]).text("] - ").text(match value {
            0 => "access fully granted",
            8..=14 => "proprietary",
            15 => denied,
            _ => "RFU",
        });
    }
}

fn say_card(card: &Ultralight<'_>, page: &mut Page<'_>) {
    let spaced = |bytes: &[u8], page: &mut Page<'_>| {
        for byte in bytes {
            page.text(" ").hex(&[*byte]);
        }
    };
    page.text("Tech: ISO 14443-").text(if card.sak & 0x20 != 0 { "4" } else { "3" }).text(" (NFC-A)\nUID:");
    spaced(card.uid, page);
    page.text("\nATQA:");
    spaced(&[card.atqa[1], card.atqa[0]], page);
    page.text("  \nSAK:");
    spaced(&[card.sak], page);
    page.text("\nPages Read: ").number(card.read.into()).text("/").number(card.page_count.into());
    if card.read != card.page_count {
        page.text("\nPassword-protected pages!");
    }
    for (number, counter) in card.counters.iter().enumerate() {
        page.text("\nCounter ").number(number as u64).text(": ").number(counter.count.into());
    }
    let [first, _, third, container] = card.pages;
    page.text("\r\nBCC0: ").hex(&first[3..]).text("\r\nBCC1: ").hex(&third[..1]).text("\r\n");
    say_container(container, page);
}

fn say_counters(card: &Ultralight<'_>, page: &mut Page<'_>) {
    let first = match card.has_counters {
        Counters::None => return,
        Counters::One => 2,
        Counters::All => 0,
    };
    page.text("\x1b[32m\r\n\n\tTag counters\r\n\x1b[0m");
    for (number, counter) in card.counters.iter().enumerate().skip(first) {
        page.text("Counter [").number(number as u64).text("]: ");
        say_spaced(&counter.count.to_le_bytes()[..3], page);
        page.text(" Value: ").number(counter.count.into());
        if let Some(tearing) = counter.tearing {
            page.text("\r\nTearing [").number(number as u64).text("]: [").hex(&[tearing]).text("] ");
            page.text(if tearing == 0xbd { "(ok)" } else { "" });
        }
        page.text(if number == 2 { "" } else { "\r\n" });
    }
}

fn say_version(version: [u8; 8], maker: impl FnOnce(&mut Page<'_>), page: &mut Page<'_>) {
    let [_, _, product, kind, major, minor, size, protocol] = version;
    page.text("\x1b[32m\r\n\n\tTag Version\r\n\x1b[0mRaw bytes: ");
    say_spaced(&version, page);
    page.text("\r\nVendor ID: ");
    maker(page);
    page.text("\r\nProduct type: ").hex(&[product]);
    page.text("\r\nProtocol type: ").hex(&[protocol]);
    page.text(if protocol == 3 { ", ISO14443-3 Compliant" } else { "" });
    page.text("\r\nProduct subtype: [").hex(&[kind]).text(if kind == 1 { "], 17 pF" } else { "], 50pF" });
    page.text("\r\nMajor version: ").hex(&[major]).text("\r\nMinor version: ").hex(&[minor]);
    // The last bit says that it is between two sizes.
    let least = 1_u64.checked_shl((size >> 1).into()).unwrap_or(0);
    page.text("\r\nSize: [").hex(&[size]).text("], (").number(least);
    if size & 1 != 0 {
        page.text(" <-> ").number(least << 1);
    }
    page.text(" bytes)");
}

fn say_exchange(sent: &[u8], check: Option<[u8; 2]>, ended: Result<(), CardTrouble>, page: &mut Page<'_>) {
    page.text("Tx: ");
    say_spaced(sent, page);
    say_spaced(check.as_ref().map_or(&[], |check| check), page);
    if let Err(trouble) = ended {
        page.text("\r\nError: \"").text(trouble_of_exchange(trouble)).text("\"\r\n");
    }
}

impl<N: Nfc, H: Has> NfcCommands<N, H> {
    pub const fn new(nfc: N) -> Self {
        Self { nfc, has: PhantomData }
    }

    async fn end(&mut self) -> Next {
        self.nfc.stop().await;
        Next::Done
    }

    async fn say_maker(&mut self, number: u8, page: &mut Page<'_>) {
        let mut name = [0; 64];
        match self.nfc.maker(number, &mut name).await {
            Some(length) => _ = page.number(number.into()).text(", ").raw(&name[..length.min(name.len())]),
            None => _ = page.text("unknown"),
        }
    }

    fn say_kinds(&self, page: &mut Page<'_>) {
        page.text("Protocols detected: ");
        for (number, kind) in (0..).map_while(|number| Some((number, self.nfc.found(number)?))) {
            page.text(if number == 0 { "" } else { ", " }).text(kind.name());
        }
        page.text("\r\n");
    }

    fn say_tree(&self, page: &mut Page<'_>) {
        page.text("Protocols detected: \r\n");
        for (number, kind) in (0..).map_while(|number| Some((number, self.nfc.found(number)?))) {
            page.text("Protocol [").number(number as u64 + 1).text("]: ");
            let below = kind.below();
            for kind in [below.and_then(Kind::below), below].into_iter().flatten() {
                page.text(kind.name()).text(" -> ");
            }
            page.text(kind.name()).text("\r\n");
        }
    }

    async fn emulate(&mut self, path: &str, step: &mut Acting, now: u64, page: &mut Page<'_>) -> Next {
        match step {
            Acting::Begins => {
                self.nfc.start(Work::Open(path)).await;
                *step = Acting::Opens;
                return Next::At(now + LOOK_EVERY);
            }
            Acting::Opens if self.nfc.ended().is_none() => return Next::At(now + LOOK_EVERY),
            Acting::Opens => {}
            Acting::Acts => return Next::Listen,
        }
        match self.nfc.opened() {
            Ok(kind) if kind.can_emulate() => {
                self.nfc.start(Work::Emulate(path)).await;
                *step = Acting::Acts;
                page.text("\r\nEmulating. Press Ctrl+C to abort\r\n");
                return Next::Listen;
            }
            Ok(kind) => say_red("Error. Emulation for ", kind.name(), " is not supported\r\n", page),
            Err(NotLoaded::NoFile) => say_red("Wrong path '", path, "'.\r\n", page),
            Err(NotLoaded::BadFile) => say_red("Failed to load '", path, "'.\r\n", page),
        }
        self.end().await
    }

    async fn field(&mut self, is_on: &mut bool, page: &mut Page<'_>) -> Next {
        if !*is_on {
            *is_on = true;
            self.nfc.start(Work::Field).await;
            page.text("Field is on. Don't leave device in this mode for too long.\r\n");
            page.text("Press Ctrl+C to abort\r\n");
        }
        Next::Listen
    }

    async fn scan(&mut self, as_tree: bool, is_on: &mut bool, now: u64, page: &mut Page<'_>) -> Next {
        if !*is_on {
            *is_on = true;
            self.nfc.start(Work::Scan).await;
            page.text("Press Ctrl+C to abort\r\n\n");
            return Next::At(now + LOOK_EVERY);
        }
        if self.nfc.ended().is_none() {
            return Next::At(now + LOOK_EVERY);
        }
        if as_tree {
            self.say_tree(page);
        } else {
            self.say_kinds(page);
        }
        self.end().await
    }

    async fn page(
        &mut self,
        number: u16,
        bytes: Option<[u8; PAGE]>,
        is_on: &mut bool,
        now: u64,
        page: &mut Page<'_>,
    ) -> Next {
        if !*is_on {
            *is_on = true;
            self.nfc.start(bytes.map_or(Work::ReadPage(number), |bytes| Work::WritePage(number, bytes))).await;
            return Next::At(now + LOOK_EVERY);
        }
        let Some(ended) = self.nfc.ended() else { return Next::At(now + LOOK_EVERY) };
        match ended {
            Ok(()) => {
                page.text(if bytes.is_some() { "\x1b[92m\r\nSuccess\r\n\x1b[0m" } else { "\r\n" });
                page.text("Block: ").number(number.into()).text(" Data: ");
                say_spaced(&bytes.unwrap_or(self.nfc.page()), page);
                page.text("\r\n");
            }
            Err(trouble) => say_red("Error: ", trouble_of_ultralight(trouble), "", page),
        }
        self.end().await
    }

    async fn info(&mut self, part: &mut Part, now: u64, page: &mut Page<'_>) -> Next {
        match part {
            Part::Begins => {
                self.nfc.start(Work::ReadUltralight).await;
                *part = Part::Waits;
                return Next::At(now + LOOK_EVERY);
            }
            Part::Waits => match self.nfc.ended() {
                None => return Next::At(now + LOOK_EVERY),
                Some(Err(trouble)) => {
                    say_red("Error: ", trouble_of_ultralight(trouble), "", page);
                    return self.end().await;
                }
                Some(Ok(())) => {
                    let Some(card) = self.nfc.ultralight() else { return self.end().await };
                    page.text("\x1b[32m\r\n\tTag information\r\n\x1b[0mType: \x1b[33m").text(card.name);
                    page.text("\r\n\x1b[0mVendor ID: ");
                    let maker = card.uid.first().copied().unwrap_or(0);
                    self.say_maker(maker, page).await;
                    page.text("\r\n");
                    if let Some(card) = self.nfc.ultralight() {
                        say_card(&card, page);
                    }
                    *part = Part::Counters;
                }
            },
            Part::Counters => {
                if let Some(card) = self.nfc.ultralight() {
                    say_counters(&card, page);
                }
                *part = Part::Signature;
            }
            Part::Signature => {
                if let Some(signature) = self.nfc.ultralight().and_then(|card| card.signature) {
                    page.text("\x1b[32m\r\n\n\tTag signature\r\n\x1b[0mECC signature: ");
                    say_spaced(signature, page);
                }
                *part = Part::Version;
            }
            Part::Version => {
                if let Some(version) = self.nfc.ultralight().and_then(|card| card.version) {
                    let mut bytes = [0; 80];
                    let mut maker = Page::new(&mut bytes);
                    self.say_maker(version[1], &mut maker).await;
                    say_version(version, |page| _ = page.raw(maker.written()), page);
                }
                return self.end().await;
            }
        }
        Next::More
    }

    async fn is_place_good(&mut self, path: &str, page: &mut Page<'_>) -> bool {
        match self.nfc.place(path).await {
            Place::Free => return true,
            Place::NoFolder => {
                let folder = path.rsplit_once('/').map_or(".", |(folder, _)| folder);
                say_red("Path '", folder, "' doesn't exist\r\n", page);
            }
            Place::Taken => say_red("File '", path, "' already exists\r\n", page),
        }
        false
    }

    async fn dump(
        &mut self,
        path: &mut Name,
        kind: &mut Option<Kind>,
        key: Option<CardKey>,
        timeout: u32,
        step: &mut Dumping,
        around: Around<'_, '_>,
    ) -> Next {
        let Around { now, page, .. } = around;
        let ended = match step {
            Dumping::Begins => {
                if path.bytes().is_empty() {
                    *path = name_for(self.nfc.time());
                } else if !self.is_place_good(path.text(), page).await {
                    return self.end().await;
                }
                if kind.is_some() {
                    *step = Dumping::Found;
                    return Next::More;
                }
                self.nfc.start(Work::Scan).await;
                *step = Dumping::Scans { until: now + u64::from(timeout) };
                return Next::At(now + LOOK_EVERY);
            }
            Dumping::Found => {
                let Some(kind) = *kind else { return self.end().await };
                page.text("Dumping as \"").text(kind.name()).text("\"\r\n");
                if self.nfc.found(1).is_some() {
                    page.text("Use '-p' key to specify another protocol\r\n");
                }
                self.nfc.start(Work::Dump(kind, key)).await;
                *step = Dumping::Reads { until: now + u64::from(timeout) };
                return Next::At(now + LOOK_EVERY);
            }
            Dumping::Scans { until } | Dumping::Reads { until } => match self.nfc.ended() {
                None if now < *until => return Next::At(now + LOOK_EVERY),
                None => Err(self.nfc.why_late()),
                Some(ended) => ended,
            },
            Dumping::Saves => {
                match self.nfc.ended() {
                    None => return Next::At(now + LOOK_EVERY),
                    Some(Ok(())) => _ = page.text("Dump saved to '").text(path.text()).text("'\r\n"),
                    Some(Err(_)) => say_red("Error: failed to save '", path.text(), "'\r\n", page),
                }
                return self.end().await;
            }
        };
        match ended {
            Err(trouble) => say_red("Error: ", trouble_of_dump(trouble), "\r\n", page),
            Ok(()) if matches!(step, Dumping::Scans { .. }) => {
                *kind = self.nfc.found(0);
                if kind.is_some() {
                    self.say_kinds(page);
                    *step = Dumping::Found;
                    return Next::More;
                }
                say_red("Error: ", "this kind of card cannot be read here", "\r\n", page);
            }
            Ok(()) => {
                self.nfc.start(Work::Save(path.text())).await;
                *step = Dumping::Saves;
                return Next::At(now + LOOK_EVERY);
            }
        }
        self.end().await
    }

    async fn exchange(&mut self, exchange: Exchange<'_>, keeps: bool, step: &mut Talk, around: Around<'_, '_>) -> Next {
        let Around { now, page, .. } = around;
        match step {
            Talk::Begins | Talk::Detects => {
                self.nfc.start(Work::Exchange(exchange)).await;
                *step = Talk::Waits;
                Next::At(now + LOOK_EVERY)
            }
            Talk::Waits => {
                let Some(ended) = self.nfc.ended() else { return Next::At(now + LOOK_EVERY) };
                let answer = self.nfc.answer();
                if let Some(card) = answer.card {
                    say_chosen(card, page);
                }
                say_exchange(exchange.bytes, answer.check, ended, page);
                *step = Talk::Received;
                Next::More
            }
            Talk::Received => {
                let bytes = self.nfc.answer().bytes;
                if !bytes.is_empty() {
                    page.text("\r\nRx: ");
                    say_spaced(bytes, page);
                }
                if keeps { Next::Keeps } else { self.end().await }
            }
        }
    }

    async fn apdu(
        &mut self,
        protocol: &mut Option<Protocol>,
        tried: &mut usize,
        payloads: &[u8],
        at: &mut usize,
        step: &mut Talk,
        around: Around<'_, '_>,
    ) -> Next {
        let Around { now, page, .. } = around;
        let payload = payloads.get(*at).and_then(|size| payloads.get(*at + 1..)?.get(..usize::from(*size)));
        match (*step, *protocol, payload) {
            (Talk::Begins, None, _) => {
                let Some((_, wanted)) = PROTOCOLS.get(*tried) else {
                    say_red("Error: ", trouble_of_exchange(CardTrouble::NotPresent), "\r\n", page);
                    return self.end().await;
                };
                self.nfc.start(Work::Detect(*wanted)).await;
                *step = Talk::Detects;
            }
            (Talk::Detects, ..) => match self.nfc.ended() {
                None => {}
                Some(ended) => {
                    if let (Ok(()), Some((_, found))) = (ended, PROTOCOLS.get(*tried)) {
                        *protocol = Some(*found);
                        page.text("Detected tag: ").text(PROTOCOL_NAMES[*tried]).text("\r\n");
                    }
                    *tried += 1;
                    *step = Talk::Begins;
                    return Next::More;
                }
            },
            (Talk::Begins, Some(protocol), Some(payload)) => {
                self.nfc.start(Work::Send(protocol, payload)).await;
                *step = Talk::Waits;
            }
            (Talk::Waits, _, Some(payload)) => {
                let Some(ended) = self.nfc.ended() else { return Next::At(now + LOOK_EVERY) };
                page.text("\r\n");
                say_exchange(payload, None, ended, page);
                if ended.is_err() {
                    return self.end().await;
                }
                *step = Talk::Received;
                return Next::More;
            }
            (Talk::Received, _, Some(payload)) => {
                let bytes = self.nfc.answer().bytes;
                if !bytes.is_empty() {
                    page.text("\r\nRx: ");
                    say_spaced(bytes, page);
                    page.text("\r\n");
                }
                *at += 1 + payload.len();
                *step = Talk::Begins;
                return Next::More;
            }
            (_, _, None) => return self.end().await,
        }
        Next::At(now + LOOK_EVERY)
    }
}

fn say_fault(action: Option<&Action>, why: Why, key: &[u8], value: &[u8], page: &mut Page<'_>) {
    if why != Why::Help {
        page.text("\x1b[31mError: ");
        let mut say = |before: &str, after: &str| _ = page.text(before).raw(key).text(after);
        match why {
            Why::Help => {}
            Why::NoAction => say("Action not found", ""),
            Why::UnknownKey => say("Key '", "' is not supported"),
            Why::NotInGroup => say("Parameter key '", "' can't be grouped"),
            Why::Twice => say("Duplicated key '", "'"),
            Why::NoValue => say("Missing value for '", "'"),
            Why::BadValue => {
                page.text("Unable to parse value '").raw(value).text("' for key '").raw(key).text("'");
            }
            Why::TooLong => {
                say("Too much for key '", "': 255 bytes in a payload, and 512 in all with one more for each");
            }
            Why::KeysMissing => say("Some required keys missing", ""),
        }
        page.text("\r\n\x1b[0m");
    }
    page.text("\n");
    if let Some(action) = action {
        return action.say_help(page);
    }
    page.text("mfu - \"Mifare Ultralight specific commands\"\r\nPossible actions: \r\n");
    for action in ULTRALIGHT_ACTIONS {
        page.text("\t").text(action.name).text("\t-\t").text(action.about).text("\r\n");
    }
}

/// A name for a file that nobody named.
fn name_for(time: Moment) -> Name {
    let mut name = Name::EMPTY;
    let mut bytes = [0; 40];
    let mut page = Page::new(&mut bytes);
    page.text("/ext/nfc/dump-").digits(time.year.into(), 10, 4);
    for (before, number) in [("", time.month), ("", time.day), ("-", time.hour), ("", time.minute), ("", time.second)] {
        page.text(before).digits(number.into(), 10, 2);
    }
    page.text(".nfc").written().iter().all(|byte| name.push(*byte));
    name
}

/// As much of it as there is room for.
fn cut<const ROOM: usize>(text: &str) -> Text<ROOM> {
    let mut cut = Text::EMPTY;
    text.bytes().all(|byte| cut.push(byte));
    cut
}

impl<N: Nfc, H: Has> Commands for NfcCommands<N, H> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        if self.nfc.is_busy() {
            return Err(BUSY);
        }
        let action = match command.name {
            "apdu" => &APDU,
            "dump" => &DUMP,
            "emulate" => &EMULATE,
            "raw" => &RAW,
            "scanner" => &SCANNER,
            "mfu" => {
                let word = arguments.word();
                match ULTRALIGHT_ACTIONS.into_iter().find(|action| Some(action.name) == word) {
                    Some(action) => action,
                    None => {
                        return Ok(Run::Fails {
                            action: None,
                            why: Why::NoAction,
                            key: Text::EMPTY,
                            value: Text::EMPTY,
                        });
                    }
                }
            }
            _ => return Ok(Run::Field { is_on: false }),
        };
        Ok(match action.read(arguments) {
            Ok(found) => run(action, found),
            Err(Fault { why, key, value }) => {
                Run::Fails { action: Some(action), why, key: cut(key), value: cut(value) }
            }
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Fails { .. } => Effect::Open,
            Run::Scan { .. } | Run::Page { bytes: None, .. } | Run::Info(_) => Effect::Listens,
            // The card counts a wrong key, and some lock themselves after a few.
            Run::Dump { key: Some(_), .. } => Effect::WritesTag,
            Run::Dump { .. } => Effect::Changes,
            Run::Field { .. } | Run::Emulate { .. } => Effect::Sends,
            // Nobody knows what the bytes do to the card.
            Run::Raw { .. } | Run::Apdu { .. } | Run::Page { .. } => Effect::WritesTag,
        }
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Field { .. } | Run::Scan { .. } | Run::Emulate { .. } | Run::Dump { .. } => Hears::OnlyStop,
            _ => Hears::Stop,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let now = around.now;
        let next = match run {
            Run::Fails { action, why, key, value } => {
                say_fault(*action, *why, key.bytes(), value.bytes(), around.page);
                return self.end().await;
            }
            Run::Field { is_on } => only!(H::TALKS, self.field(is_on, around.page)),
            Run::Scan { as_tree, is_on } => only!(H::SCANS, self.scan(*as_tree, is_on, now, around.page)),
            Run::Emulate { path, step } => only!(H::FILES, self.emulate(path.text(), step, now, around.page)),
            Run::Dump { path, kind, key, timeout, step } => {
                only!(H::FILES, self.dump(path, kind, *key, *timeout, step, around))
            }
            Run::Page { number, bytes, is_on } => {
                only!(H::PAGES, self.page(*number, *bytes, is_on, now, around.page))
            }
            Run::Info(part) => only!(H::PAGES, self.info(part, now, around.page)),
            Run::Raw { technology, selects, adds_check, waits, keeps, bytes, step } => {
                let exchange = Exchange {
                    technology: *technology,
                    selects: *selects,
                    adds_check: *adds_check,
                    waits: *waits,
                    bytes: bytes.bytes(),
                };
                only!(H::TALKS, self.exchange(exchange, *keeps, step, around))
            }
            Run::Apdu { protocol, tried, payloads, at, step } => {
                only!(H::TALKS, self.apdu(protocol, tried, payloads.bytes(), at, step, around))
            }
        };
        next.unwrap_or(Next::Done)
    }

    async fn stop(&mut self, _: &mut Run) {
        self.nfc.stop().await;
    }

    async fn release(&mut self) {
        self.nfc.stop().await;
    }
}

/// What a line that is right wants.
fn run(action: &'static Action, found: [Option<&str>; MOST_KEYS]) -> Run {
    let read = match (action.name, found) {
        ("apdu", [protocol, Some(text), ..]) => payloads(text).ok().map(|payloads| Run::Apdu {
            protocol: protocol.and_then(|text| one_of(&PROTOCOLS, text)),
            tried: 0,
            payloads,
            at: 0,
            step: Talk::Begins,
        }),
        ("dump", [key, kind, path, timeout, ..]) => Some(Run::Dump {
            path: cut(path.unwrap_or_default()),
            kind: kind.and_then(|text| one_of(&KINDS, text)),
            key: key.and_then(card_key),
            timeout: timeout.and_then(number).unwrap_or(5_000),
            step: Dumping::Begins,
        }),
        ("emulate", [Some(path), ..]) => Some(Run::Emulate { path: cut(path), step: Acting::Begins }),
        ("raw", [waits, keeps, adds_check, selects, Some(technology), Some(text)]) => {
            one_of(&TECHNOLOGIES, technology).zip(frame(text)).map(|(technology, bytes)| Run::Raw {
                technology,
                selects: selects.is_some(),
                adds_check: adds_check.is_some(),
                waits: waits.and_then(number).filter(|waits| *waits > 0),
                keeps: keeps.is_some(),
                bytes,
                step: Talk::Begins,
            })
        }
        ("scanner", [tree, ..]) => Some(Run::Scan { as_tree: tree.is_some(), is_on: false }),
        ("rdbl", [Some(block), ..]) => number(block).map(|number| Run::Page { number, bytes: None, is_on: false }),
        ("wrbl", [Some(block), Some(text), ..]) => {
            number(block).zip(bytes(text)).map(|(number, bytes)| Run::Page { number, bytes: Some(bytes), is_on: false })
        }
        ("info", _) => Some(Run::Info(Part::Begins)),
        _ => None,
    };
    read.unwrap_or(Run::Fails { action: Some(action), why: Why::Help, key: Text::EMPTY, value: Text::EMPTY })
}
