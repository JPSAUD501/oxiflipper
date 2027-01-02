// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Display};
use core::slice;

use oxiflipper_files::{Data, Error, Fault, Line, Part};
use oxiflipper_nfc::file::{Head, Load, Stored};
use oxiflipper_nfc::{Protocol, Seen, a};

use crate::card::MOST_PAGES;
use crate::{Card, Counters, Model};

/// The layout of the lines. The first one did not say which model it is, nor how many pages were read.
const LAYOUT: u32 = 2;
/// Only in our files, when the number of the pages that were read does not say which ones.
const NO_PAGES: &str = "Pages not read";
/// Only in our files, with the number of a counter that has a zero there because nobody read it. Momentum opens no file without
/// the counters, and skips lines that it does not know.
const NO_COUNTER: &str = "Counter not read";
const NO_TEARING: &str = "Tearing not read";

/// The start of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Name(&'static str),
    /// Of several lines with the same name.
    Numbered(&'static str, u16),
}

impl From<&'static str> for Key {
    fn from(name: &'static str) -> Self {
        Self::Name(name)
    }
}

impl oxiflipper_files::Key for Key {}

impl Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => f.write_str(name),
            Self::Numbered(name, number) => write!(f, "{name} {number}"),
        }
    }
}

/// Reads the part of a file that belongs to a tag of this family into a card.
///
/// The lines can come in any order. A card that was not finished well is empty.
#[derive(Debug)]
pub struct Loading<'a> {
    card: &'a mut Card,
    base: a::Loading,
    layout: Option<u32>,
    /// Of a version 2 or 3 of the file, where it is the kind of the card.
    old_model: Option<Model>,
    model: Option<Model>,
    total: Option<u16>,
    read: Option<u16>,
    has_signature: bool,
    has_version: bool,
    has_failed: bool,
    /// The counters whose zeros are none, and their flags.
    lacks: [[bool; 3]; 2],
    /// The pages that are said to be missing.
    holes: Seen<{ MOST_PAGES.div_ceil(32) as usize }>,
}

impl<'a> Loading<'a> {
    pub fn new(card: &'a mut Card) -> Self {
        Self {
            card,
            base: a::Loading::default(),
            layout: None,
            old_model: None,
            model: None,
            total: None,
            read: None,
            has_signature: false,
            has_version: false,
            has_failed: false,
            lacks: [[false; 3]; 2],
            holes: Seen::new(MOST_PAGES),
        }
    }

    fn missing(&self) -> Option<&'static str> {
        let has_layout = self.layout.is_some_and(|layout| layout >= LAYOUT);
        let missing = [
            (has_layout && self.model.is_none(), "NTAG/Ultralight type"),
            (!self.has_signature, "Signature"),
            (!self.has_version, "Mifare version"),
            (self.card.counters.iter().any(Option::is_none), "Counter"),
            (self.card.tearing.iter().any(Option::is_none), "Tearing"),
            (self.total.is_none(), "Pages total"),
            (has_layout && self.read.is_none(), "Pages read"),
            ((0..self.total.unwrap_or(0)).any(|at| !self.card.seen.has(at)), "Page"),
        ];
        missing.into_iter().find(|(is_missing, _)| *is_missing).map(|(_, name)| name)
    }

    fn complete(&mut self) -> Result<(), Fault> {
        self.base.finish()?;
        if let Some(name) = self.missing() {
            return Err(Fault::Missing(name));
        }
        self.card.identity = self.base.identity().ok_or(Fault::Missing("UID"))?;
        // Momentum takes a new file with the first layout for an Ultralight too.
        self.card.model = self.model.or(self.old_model).unwrap_or(Model::Ultralight);

        let [counters, tearing] = self.lacks;
        self.card
            .counters
            .iter_mut()
            .zip(counters)
            .filter(|(_, lacks)| *lacks)
            .for_each(|(counter, _)| *counter = None);
        self.card.tearing.iter_mut().zip(tearing).filter(|(_, lacks)| *lacks).for_each(|(flag, _)| *flag = None);

        let total = self.total.unwrap_or(0);
        let read = self.read.unwrap_or(total);
        let has_holes = self.holes.count() > 0;
        self.card.seen = Seen::new(total);
        for at in 0..total {
            if if has_holes { !self.holes.has(at) } else { is_read(self.card.model, total, read, at) } {
                self.card.seen.mark(at);
            }
        }
        Ok(())
    }
}

/// Whether this page is one of those that were read, by their number in the file.
fn is_read(model: Model, total: u16, read: u16, at: u16) -> bool {
    let hidden = model.hidden();
    let lacks_hidden = model.settings().is_some() && hidden.end <= total && read == total - 2;
    if lacks_hidden { !hidden.contains(&at) } else { at < read }
}

impl Load for Loading<'_> {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        self.card.clear();
        self.card.seen = Seen::new(MOST_PAGES);
        self.old_model = head.model.and_then(Model::named);
        self.base.open(head)
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        if self.base.read(part)? {
            return Ok(true);
        }
        let Some(field) = part.field else { return Ok(false) };
        let value = field.value;
        let pages = || match value.numbers::<u32>().one() {
            Ok(count @ 0..=510) => Ok(count as u16),
            Ok(_) => Err(value.error(Fault::OutOfRange)),
            Err(error) => Err(error),
        };
        match field.key {
            "Data format version" if self.layout.is_none() => self.layout = Some(value.numbers().one()?),
            "NTAG/Ultralight type" if self.model.is_none() => {
                self.model = Some(Model::named(value.text()?).ok_or(value.error(Fault::Unknown))?);
            }
            "Signature" if !self.has_signature => {
                self.card.signature = value.bytes().all()?;
                self.has_signature = true;
            }
            "Mifare version" if !self.has_version => {
                self.card.version = value.bytes().all()?;
                self.has_version = true;
            }
            "Pages total" if self.total.is_none() => self.total = Some(pages()?),
            "Pages read" if self.read.is_none() => self.read = Some(pages()?),
            "Failed authentication attempts" if !self.has_failed => {
                self.card.failed_logins = value.numbers().one()?;
                self.has_failed = true;
            }
            NO_PAGES => {
                for page in value.numbers() {
                    self.holes.mark(page?);
                }
            }
            key => {
                let Some((name, Ok(number))) = key.rsplit_once(' ').map(|(name, number)| (name, number.parse::<u16>()))
                else {
                    return Ok(false);
                };
                let at = usize::from(number);
                match name {
                    "Page" if number < MOST_PAGES && !self.card.seen.has(number) => {
                        self.card.set(number, value.bytes().all()?);
                    }
                    "Counter" if self.card.counters.get(at) == Some(&None) => {
                        self.card.counters[at] = Some(value.numbers().one()?);
                    }
                    "Tearing" if self.card.tearing.get(at) == Some(&None) => {
                        self.card.tearing[at] = Some(value.bytes().one()?);
                    }
                    NO_COUNTER | NO_TEARING if at < 3 => {
                        self.lacks[usize::from(name == NO_TEARING)][at] = value.switches().one()?;
                    }
                    _ => return Ok(false),
                }
            }
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        let result = self.complete();
        if result.is_err() {
            self.card.clear();
        }
        result
    }
}

impl Card {
    /// How many pages the file says were read. It has only this number for them, so it is where the first one is missing.
    ///
    /// The password and its answer are an exception: when only these are missing, it is two less than all.
    fn read_in_file(&self) -> u16 {
        let total = self.total();
        let hidden = self.model.hidden();
        let mut missing = self.missing();
        match (missing.next(), missing.next()) {
            (None, _) => total,
            (Some(only), None) if self.model.settings().is_some() && only == hidden => total - 2,
            // The same number for something else.
            (Some(first), _) if first.start + 2 == total && self.model.is_plus() => total - 3,
            (Some(first), _) => first.start,
        }
    }
}

impl Stored for Card {
    type Key = Key;

    fn protocol(&self) -> Protocol {
        Protocol::Ultralight
    }

    fn uid(&self) -> &[u8] {
        self.identity.uid.bytes()
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Key>> {
        let (total, read) = (self.total(), self.read_in_file());
        let start = [
            Line::Comment("NTAG/Ultralight specific data"),
            Line::Field("Data format version".into(), Data::Number(LAYOUT)),
            Line::Field("NTAG/Ultralight type".into(), Data::Text(self.model.name())),
            Line::Field("Signature".into(), Data::Bytes(&self.signature)),
            Line::Field("Mifare version".into(), Data::Bytes(&self.version)),
        ];
        let counters = (0..3_u16).zip(self.counters.iter().zip(&self.tearing)).flat_map(|(at, (counter, tearing))| {
            let tearing = tearing.as_ref().map_or(&[0][..], slice::from_ref);
            [
                Line::Field(Key::Numbered("Counter", at), Data::Number(counter.unwrap_or_default())),
                Line::Field(Key::Numbered("Tearing", at), Data::Bytes(tearing)),
            ]
        });
        let lacks = (0..3_u16).zip(self.counters.iter().zip(&self.tearing)).flat_map(|(at, (counter, tearing))| {
            let (has_counter, has_tearing) = match self.model.counters() {
                Counters::None => (false, false),
                Counters::Three => (true, true),
                Counters::Readings => (at == 2, false),
            };
            let line =
                |name, is_there: bool| is_there.then_some(Line::Field(Key::Numbered(name, at), Data::Switch(true)));
            [line(NO_COUNTER, has_counter && counter.is_none()), line(NO_TEARING, has_tearing && tearing.is_none())]
        });
        let counts = [
            Line::Field("Pages total".into(), Data::Number(total.into())),
            Line::Field("Pages read".into(), Data::Number(read.into())),
        ];
        let is_told = (0..total).all(|at| self.seen.has(at) == is_read(self.model, total, read, at));
        let holes = (!is_told).then_some(Line::Field(NO_PAGES.into(), Data::Items(&self.seen)));
        let pages =
            (0..total).zip(&self.pages).map(|(at, page)| Line::Field(Key::Numbered("Page", at), Data::Bytes(page)));
        let failed = Line::Field("Failed authentication attempts".into(), Data::Number(self.failed_logins));
        self.identity
            .lines()
            .chain(start)
            .chain(counters)
            .chain(lacks.flatten())
            .chain(counts)
            .chain(holes)
            .chain(pages)
            .chain([failed])
    }
}
