// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault, Field, Header, Kind, Part, Value};

use crate::Text;
use crate::{
    animation::byte,
    dark::{DARK, stays},
};

// Any version is read, because Momentum does not look at it either.
const KINDS: &[Kind<()>] = &[Kind { name: "Flipper Animation Manifest", versions: 0..=u32::MAX, kind: () }];

/// An animation that the home screen may play, and for whom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry<'a> {
    /// The folder that it is in.
    pub name: &'a str,
    /// How annoyed the dolphin is, from 0 to 14.
    pub butthurt: Span,
    /// From 1 to 30.
    pub level: Span,
    /// How often it plays, next to the others.
    pub weight: u8,
    /// The list says that none of its animations is turned over on a dark display.
    pub stays: bool,
}

/// From one number to another, with both of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub least: u8,
    pub most: u8,
}

/// What there is besides the list of the card: these two are inside the firmware.
pub const BUILT_IN: [Entry<'static>; 2] = {
    const BUTTHURT: Span = Span { least: 0, most: 14 };
    const LEVEL: Span = Span { least: 1, most: 30 };
    [
        Entry { name: Entry::TIRED_BATTERY, butthurt: BUTTHURT, level: LEVEL, weight: 3, stays: false },
        Entry { name: Entry::NO_CARD, butthurt: BUTTHURT, level: LEVEL, weight: 6, stays: false },
    ]
};

/// Reads the list of the animations, `manifest.txt`, one after the other.
///
/// One that is wrong does not hide those that come after it.
#[derive(Debug)]
pub struct ManifestReader {
    header: Header<()>,
    line: u32,
    name: Text<{ Entry::LONGEST_NAME }>,
    draft: Option<Draft>,
    stays: bool,
}

#[derive(Clone, Copy, Default, Debug)]
struct Draft {
    line: u32,
    least_butthurt: Option<u8>,
    most_butthurt: Option<u8>,
    least_level: Option<u8>,
    most_level: Option<u8>,
    weight: Option<u8>,
}

impl Entry<'_> {
    pub const LONGEST_NAME: usize = 64;

    /// Plays only while the battery does not hold its charge as it did.
    pub const TIRED_BATTERY: &'static str = "L1_BadBattery_128x47";
    /// Plays only while there is no card.
    pub const NO_CARD: &'static str = "L1_NoSd_128x49";
    /// Takes the place of one that cannot be read, and never plays by chance.
    pub const BROKEN: &'static str = "L1_AnimationError_128x64";
}

impl Span {
    pub const fn has(self, number: u8) -> bool {
        self.least <= number && number <= self.most
    }
}

impl Default for ManifestReader {
    fn default() -> Self {
        Self::new()
    }
}

impl ManifestReader {
    pub const fn new() -> Self {
        Self { header: Header::new(KINDS), line: 1, name: Text::EMPTY, draft: None, stays: false }
    }

    /// Gives an entry as soon as all of it was read, or says what is wrong with it. Both are about the last `Name` that
    /// came before this part, also when this part has the next one.
    pub fn read(&mut self, part: &Part<'_>) -> Result<Option<Entry<'_>>, Error> {
        self.line = part.place.line;
        self.header.read(part)?;
        let (None, Some(Field { key, value })) = (self.header.missing(), part.field) else { return Ok(None) };
        if key == "Name" {
            let before = self.draft.take().map(Draft::missing);
            let name = value.text()?;
            self.name = Text::new(name).ok_or(value.error(Fault::TooLong))?;
            self.draft = Some(Draft { line: part.place.line, ..Draft::default() });
            return before.map_or(Ok(None), Err);
        }
        let Some(draft) = &mut self.draft else {
            if key == DARK {
                self.stays = stays(value)?;
            }
            return Ok(None);
        };
        let stays = self.stays;
        let entry = draft.read(key, value).map(|()| draft.entry(self.name.as_str(), stays).filter(|_| part.is_last));
        if !matches!(entry, Ok(None)) {
            self.draft = None;
        }
        entry
    }

    /// What is wrong with the file, when it ends in the middle of its header or of an entry.
    pub fn finish(&self) -> Option<Error> {
        match self.header.missing() {
            Some(fault) => Some(Error { line: self.line, fault }),
            None => self.draft.map(Draft::missing),
        }
    }
}

impl Draft {
    fn read(&mut self, key: &str, value: Value<'_>) -> Result<(), Error> {
        let place = match key {
            "Min butthurt" => &mut self.least_butthurt,
            "Max butthurt" => &mut self.most_butthurt,
            "Min level" => &mut self.least_level,
            "Max level" => &mut self.most_level,
            "Weight" => &mut self.weight,
            _ => return Ok(()),
        };
        *place = Some(byte(value)?);
        Ok(())
    }

    fn entry(self, name: &str, stays: bool) -> Option<Entry<'_>> {
        Some(Entry {
            name,
            butthurt: Span { least: self.least_butthurt?, most: self.most_butthurt? },
            level: Span { least: self.least_level?, most: self.most_level? },
            weight: self.weight?,
            stays,
        })
    }

    fn missing(self) -> Error {
        let key = match self {
            Self { least_butthurt: None, .. } => "Min butthurt",
            Self { most_butthurt: None, .. } => "Max butthurt",
            Self { least_level: None, .. } => "Min level",
            Self { most_level: None, .. } => "Max level",
            Self { .. } => "Weight",
        };
        Error { line: self.line, fault: Fault::Missing(key) }
    }
}
