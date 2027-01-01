// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_nfc::{Seen, a};
use oxiflipper_stays::Stays;

use crate::{Counters, Model, Secret};

/// The pages of the largest file that Momentum opens. No tag has more.
pub const MOST_PAGES: u16 = 510;

pub type Page = [u8; 4];

/// All that is known of a tag, and what is not known yet.
///
/// It is large, because an NTAG I2C is. So whoever has it lends it to the reader, the writer, the file and the emulated tag,
/// and it is never there twice.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Card {
    pub identity: a::Identity,
    pub(crate) model: Model,
    /// The answer to GET_VERSION. A tag that has none has zeros.
    pub version: [u8; 8],
    /// Made by NXP over the number of the tag. Zeros are none.
    pub signature: [u8; 32],
    pub counters: [Option<u32>; 3],
    /// `BD` is a counter that is fine. Another one lost its field while it was written.
    pub tearing: [Option<u8>; 3],
    pub failed_logins: u32,
    /// Those that are not known are here too, as the file had them, so that saving it again changes nothing.
    pub(crate) pages: [Page; MOST_PAGES as usize],
    pub(crate) seen: Seen<{ MOST_PAGES.div_ceil(32) as usize }>,
}

/// What a tag does with its password, and what it shows by itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// From this page on, the password is needed. One that the tag does not have is none.
    pub first_guarded: u8,
    pub guards_reading: bool,
    pub limit: Limit,
    /// These settings can never change again.
    pub is_final: bool,
    pub counts_readings: bool,
    pub guards_counter: bool,
    /// Of an NTAG I2C Plus: its second sector is open to nobody, or only with the password.
    pub closes_sector_1: bool,
    pub guards_sector_1: bool,
    pub has_strong_modulation: bool,
    pub mirror: Mirror,
    pub mirror_page: u8,
    pub mirror_byte: u8,
    /// What an Ultralight EV1 answers to a reader that looks for a virtual card.
    pub virtual_card: u8,
}

/// How many wrong passwords in a row lock a tag for good.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Limit {
    None,
    After(u8),
}

/// What an NTAG shows as text inside of its pages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mirror {
    None,
    Uid,
    Counter,
    UidAndCounter,
}

impl Card {
    /// One of which nothing is known.
    #[inline(always)]
    pub const fn new() -> Self {
        Self {
            identity: NOBODY,
            model: Model::Ultralight,
            version: [0; 8],
            signature: [0; 32],
            counters: [None; 3],
            tearing: [None; 3],
            failed_logins: 0,
            pages: [[0; 4]; MOST_PAGES as usize],
            seen: Seen::new(0),
        }
    }

    /// Whether a card that says this about itself can be one of the family. Other cards say it too, so it is worth a
    /// question and no more.
    pub fn may_be(identity: &a::Identity) -> bool {
        identity.atqa == NOBODY.atqa && identity.sak == NOBODY.sak
    }

    /// Forgets everything, in the memory that it has.
    pub fn clear(&mut self) {
        self.identity = NOBODY;
        self.version = [0; 8];
        self.signature = [0; 32];
        (self.counters, self.tearing) = ([None; 3], [None; 3]);
        self.failed_logins = 0;
        self.pages.fill([0; 4]);
        self.seen = Seen::new(0);
    }

    /// Whether nothing is known, not even the model.
    pub fn is_empty(&self) -> bool {
        self.seen.total() == 0
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// Makes it a tag of this model with no page read.
    pub(crate) fn become_a(&mut self, model: Model) {
        self.model = model;
        self.seen = Seen::new(model.pages());
    }

    /// How many pages there are to know. A file can say another number than its model has.
    pub fn total(&self) -> u16 {
        self.seen.total()
    }

    /// What is on a page, when it is known.
    #[inline]
    pub fn page(&self, at: u16) -> Option<Page> {
        self.seen.has(at).then(|| self.pages[usize::from(at)])
    }

    /// Changes a page of the card in memory, and knows it from then on.
    pub fn set(&mut self, at: u16, page: Page) {
        if at < self.total() {
            self.pages[usize::from(at)] = page;
            self.seen.mark(at);
        }
    }

    /// How many pages are known.
    pub fn known(&self) -> u16 {
        self.seen.count()
    }

    pub fn is_whole(&self) -> bool {
        self.seen.is_whole()
    }

    /// What nobody read, or the tag did not give away.
    pub fn missing(&self) -> impl Iterator<Item = Range<u16>> {
        self.seen.missing()
    }

    /// The next page that is not known and that a tag can show.
    pub(crate) fn next_missing(&self, from: u16) -> Option<u16> {
        let hidden = self.model.hidden();
        (from..self.model.pages().min(self.total())).find(|at| !self.seen.has(*at) && !hidden.contains(at))
    }

    /// None is when they were not read, or this model has none.
    pub fn settings(&self) -> Option<Settings> {
        let first = self.model.settings()?;
        let [mirror, _, mirror_page, first_guarded] = self.page(first)?;
        let [access, virtual_card, ..] = self.page(first + 1)?;
        let has = |bit: u8| access >> bit & 1 != 0;
        let is_ntag = self.model.counters() == Counters::Readings;
        Some(Settings {
            first_guarded,
            guards_reading: has(7),
            limit: match access & 7 {
                0 => Limit::None,
                power if self.model.is_plus() => Limit::After(1 << power),
                times => Limit::After(times),
            },
            is_final: has(6) && !self.model.is_plus(),
            counts_readings: is_ntag && has(4),
            guards_counter: is_ntag && has(3),
            closes_sector_1: self.model.is_plus() && has(5),
            guards_sector_1: self.model.is_plus() && self.page(first + 4).is_some_and(|page| page[0] & 8 != 0),
            has_strong_modulation: mirror & 4 != 0,
            mirror: match mirror >> 6 {
                1 if is_ntag => Mirror::Uid,
                2 if is_ntag => Mirror::Counter,
                3 if is_ntag => Mirror::UidAndCounter,
                _ => Mirror::None,
            },
            mirror_page,
            mirror_byte: mirror >> 4 & 3,
            virtual_card,
        })
    }

    /// The password and what the tag answers to it, when they are known.
    pub fn password(&self) -> Option<([u8; 4], [u8; 2])> {
        let first = self.model.settings()? + 2;
        let [a, b, ..] = self.page(first + 1)?;
        Some((self.page(first)?, [a, b]))
    }

    /// The key of an Ultralight C as people write it, when it is known.
    pub fn key(&self) -> Option<[u8; 16]> {
        let mut hidden = self.model.hidden();
        let pages = &self.pages[usize::from(hidden.start)..usize::from(hidden.end)];
        let is_known = hidden.all(|at| self.seen.has(at));
        pages.as_flattened().try_into().ok().filter(|_| is_known)
    }

    /// The Ultralight C has other settings: from which page on it wants its key, and whether for reading too.
    pub(crate) fn key_guards(&self) -> Option<(u8, bool)> {
        Some((self.page(42)?[0], self.page(43)?[0] & 1 == 0))
    }

    /// Keeps what opened the tag, which the tag itself never shows.
    pub(crate) fn keep(&mut self, secret: Secret, [first, second]: [u8; 2]) {
        let start = self.model.hidden().start;
        match secret {
            Secret::Password(password) if self.model.settings().is_some() => {
                self.set(start, password);
                self.set(start + 1, [first, second, 0, 0]);
            }
            Secret::Key { key, .. } if self.model == Model::UltralightC => {
                (start..).zip(key.as_chunks().0).for_each(|(at, page)| self.set(at, *page));
            }
            _ => {}
        }
    }

    /// A tag that closes its pages closes its settings too, most of the time. Momentum then writes some into the file that
    /// close the same pages, and its emulated tag goes by them. So they are here for the file, and stay unknown.
    pub(crate) fn guess_guards(&mut self) {
        let hole = self.missing().next();
        if let (Some(settings), Some(hole)) = (self.model.settings(), hole)
            && hole.start < settings
            && self.settings().is_none()
        {
            self.pages[usize::from(settings)][3] = hole.start as u8;
            self.pages[usize::from(settings) + 1][0] |= 0x80;
        }
    }

    /// Gives the card another number, with the pages that repeat it and the bytes that check it.
    ///
    /// A number that has not 7 bytes changes no page.
    pub fn set_uid(&mut self, uid: a::Uid) {
        self.identity.uid = uid;
        let a::Uid::Seven([a, b, c, d, e, f, g]) = uid else { return };
        let [_, inside, low, high] = self.pages[2];
        if self.model.has_sectors() {
            // These have the rest of who they are in the place of the bytes that check it.
            let [atqa_high, atqa_low] = self.identity.atqa;
            self.set(0, [a, b, c, d]);
            self.set(1, [e, f, g, self.identity.sak]);
            self.set(2, [atqa_low, atqa_high, low, high]);
        } else {
            self.set(0, [a, b, c, 0x88 ^ a ^ b ^ c]);
            self.set(1, [d, e, f, g]);
            self.set(2, [d ^ e ^ f ^ g, inside, low, high]);
        }
    }
}

/// Nearly every tag of the family says the same about itself.
const NOBODY: a::Identity = a::Identity { uid: a::Uid::Seven([0; 7]), atqa: [0, 0x44], sak: 0 };

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}
