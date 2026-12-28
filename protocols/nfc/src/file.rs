// SPDX-License-Identifier: GPL-3.0-only

//! The `.nfc` file: the head that every card has, and the door by which a family reads and saves its own part.
//!
//! Who opens a file gives its lines to a [`HeadReader`]. That ends with a [`Head`], which says whose the rest is. The
//! family takes it with a [`Load`]. Who saves one takes the text out of the [`Writer`] that [`save`] gives.

use core::fmt::Display;

use oxiflipper_files::{Data, Error, Fault, Header, Kind, Line, Part, Value, Writer, parts};

use crate::{Bytes, Protocol};

const NAME: &str = "Flipper NFC device";
/// From this version on, a file has the name of the protocol for every card.
const NAMES_PROTOCOLS: u32 = 4;
/// Momentum opens a file of a later version too, as if it were this one.
const KINDS: &[Kind<()>] = &[Kind { name: NAME, versions: 2..=NAMES_PROTOCOLS, kind: () }];

/// What a file says to whoever reads it as text, when the device had no room for all of the card. The lines of each family
/// say what is missing.
pub const NO_ROOM: &str = "The card has more than this. Oxiflipper had no room for the rest";

const TYPE: &str = "Device type";
const UID: &str = "UID";
const ALL_TYPES: &str = "Device type can be ISO14443-3A, ISO14443-3B, ISO14443-4A, ISO14443-4B, ISO15693-3, FeliCa, \
    NTAG/Ultralight, Mifare Classic, Mifare Plus, Mifare DESFire, SLIX, ST25TB, NTAG4xx, Type 4 Tag, EMV";

/// What the start of a file says, whatever the card is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Head {
    /// From 2 to 4. A family reads some lines in another way when it is old.
    pub version: u32,
    pub protocol: Protocol,
    /// The model of an Ultralight or an NTAG, which has no line of its own in versions 2 and 3.
    pub model: Option<&'static str>,
    pub uid: Bytes<10>,
}

#[derive(Debug)]
pub struct HeadReader {
    header: Header<()>,
    version: Option<u32>,
    card: Option<(Protocol, Option<&'static str>)>,
    line: u32,
}

/// Reads the part of a file that belongs to a family, into memory that the family has.
///
/// A family that stands on another one has the reader of that one inside, and asks it first.
pub trait Load {
    /// Starts from nothing. The fault is one of the UID.
    fn open(&mut self, head: &Head) -> Result<(), Fault>;

    /// Takes a line after the head, or says that it is not one of its own. A line that was there before does not count
    /// again.
    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error>;

    /// The file is over: whether everything that has to be there was.
    fn finish(&mut self) -> Result<(), Fault>;
}

/// A card that can be saved.
pub trait Stored {
    /// The first words of its lines, such as `Page 12`. It has those of the parts below it as they are.
    type Key: Display + From<&'static str>;

    fn protocol(&self) -> Protocol;
    fn uid(&self) -> &[u8];

    /// The lines after the head, with the comments that Momentum writes.
    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>>;
}

impl HeadReader {
    pub const fn new() -> Self {
        Self { header: Header::new(KINDS), version: None, card: None, line: 1 }
    }

    /// Gives the head with the line that ends it.
    pub fn read(&mut self, part: &Part<'_>) -> Result<Option<Head>, Error> {
        self.line = part.place.line;
        let Some(version) = self.version else {
            self.version = self.header.read(part)?.map(|(_, version)| version);
            return Ok(None);
        };
        let Some(field) = part.field else { return Ok(None) };
        match (field.key, self.card) {
            (TYPE, None) => {
                let name = field.value.text()?;
                let card = if version < NAMES_PROTOCOLS {
                    Protocol::with_old_name(name)
                } else {
                    Protocol::named(name).map(|protocol| (protocol, None))
                };
                self.card = Some(card.ok_or(field.value.error(Fault::Unknown))?);
                Ok(None)
            }
            (UID, Some((protocol, model))) => {
                let uid = bytes(field.value)?;
                if uid.is_empty() {
                    return Err(field.value.error(Fault::TooFew));
                }
                Ok(Some(Head { version, protocol, model, uid }))
            }
            _ => Ok(None),
        }
    }

    /// What is wrong with a file that ended before its head did.
    pub fn missing(&self) -> Error {
        let next = if self.card.is_some() { UID } else { TYPE };
        Error { line: self.line, fault: self.header.missing().unwrap_or(Fault::Missing(next)) }
    }
}

impl Default for HeadReader {
    fn default() -> Self {
        Self::new()
    }
}

/// All the bytes of a value, when there are not too many. A value of several parts has too many for any of these.
pub fn bytes<const ROOM: usize>(value: Value<'_>) -> Result<Bytes<ROOM>, Error> {
    let mut bytes = Bytes::new();
    for byte in value.bytes() {
        bytes.push(byte?);
    }
    if bytes.is_cut() { Err(value.error(Fault::TooMany)) } else { Ok(bytes) }
}

/// Opens a file that is in memory as a whole, when it holds a card of this kind.
pub fn load(text: &[u8], protocol: Protocol, card: &mut dyn Load) -> Result<Head, Error> {
    let mut reader = HeadReader::new();
    let mut head = None;
    let mut line = 1;
    parts(text, |part| {
        line = part.place.line;
        if head.is_some() {
            return card.read(&part).map(drop);
        }
        head = reader.read(&part)?;
        head.as_ref().map_or(Ok(()), |head| match head.protocol == protocol {
            true => card.open(head).map_err(|fault| Error { line, fault }),
            false => Err(Error { line, fault: Fault::OtherKind }),
        })
    })?;
    let head = head.ok_or(reader.missing())?;
    card.finish().map_err(|fault| Error { line, fault })?;
    Ok(head)
}

/// The text of a whole file, byte for byte as Momentum writes it.
pub fn save<S: Stored>(card: &S) -> Writer<impl Iterator<Item = Line<'_, S::Key>>> {
    let head = [
        Line::Field("Filetype".into(), Data::Text(NAME)),
        Line::Field("Version".into(), Data::Number(NAMES_PROTOCOLS)),
        Line::Comment(ALL_TYPES),
        Line::Field(TYPE.into(), Data::Text(card.protocol().name())),
        Line::Comment("UID is common for all formats"),
        Line::Field(UID.into(), Data::Bytes(card.uid())),
    ];
    Writer::new(head.into_iter().chain(card.part()))
}
