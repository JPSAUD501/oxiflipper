// SPDX-License-Identifier: GPL-3.0-only

use core::{mem, ops::Range};

use oxiflipper_nfc::{Chosen, Frame, Reaction, Tag, Told};

use crate::des::Tdes;
use crate::{Card, Counters, Limit, Mirror, Model, Page, Place, Settings, command};

/// The highest number that a counter holds.
const MOST: u32 = 0xFF_FFFF;
/// What the longest frame has room for. A real tag would give up to 256 pages at once, which no reader asks for.
const PAGES_AT_ONCE: usize = 63;

/// Where an NTAG I2C Plus shows its fast memory.
const FAST_MEMORY: u8 = 0xF0;

/// The tag that a [`Card`] is, for a reader. What the reader writes goes into the card.
///
/// It never makes anything up. A page that nobody read is refused like one behind the password, so a reader that needs it
/// goes away instead of believing it.
#[derive(Debug)]
pub struct Emulated<'a> {
    card: &'a mut Card,
    chance: u64,
    doing: Doing,
    is_open: bool,
    sector: u8,
    /// The reading of this field is counted.
    has_counted: bool,
    fast_memory: Option<[Page; 16]>,
    heard: Option<[u8; 4]>,
    has_changed: bool,
}

/// What the next frame has to be the rest of.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Doing {
    #[default]
    Nothing,
    OldWrite(u8),
    Sector,
    Proof {
        number: [u8; 8],
        sent: [u8; 8],
    },
}

enum Said {
    /// What is in the answer.
    This,
    Yes,
    /// It did what it was told, and that has no answer.
    Quietly,
    No(u8),
    /// It does not know the command. Momentum's tag says nothing then, and sleeps.
    NoCommand,
}

/// What decides about each page that one question asks for. It is found out once, because the reader waits.
struct Terms<'s> {
    settings: Option<&'s Settings>,
    hidden: Range<u16>,
    text: Option<Text>,
}

/// Where the tag shows its number or its counter as text.
struct Text {
    /// In bytes from the first page on.
    place: Range<u16>,
    /// Which letter is the first one.
    from: u16,
}

const REFUSED: Said = Said::No(command::NO);

fn yes_if(is_done: bool) -> Said {
    if is_done { Said::Yes } else { REFUSED }
}

impl<'a> Emulated<'a> {
    /// `random` is from the generator of the device. An Ultralight C needs a new number for each login.
    pub fn new(card: &'a mut Card, random: u64) -> Self {
        Self {
            card,
            chance: random | 1,
            doing: Doing::Nothing,
            is_open: false,
            sector: 0,
            has_counted: false,
            fast_memory: None,
            heard: None,
            has_changed: false,
        }
    }

    pub fn card(&self) -> &Card {
        self.card
    }

    /// The last password that a reader sent, right or wrong. With it, the real tag can be opened.
    pub fn heard_password(&self) -> Option<[u8; 4]> {
        self.heard
    }

    /// Whether the card is not the one of the file any more.
    pub fn has_changed(&self) -> bool {
        self.has_changed
    }

    #[inline]
    fn page_at(&self, page: u8) -> Option<u16> {
        self.card.model.page_at(Place { sector: self.sector, page })
    }

    /// Whether the password or a setting keeps a page from being read or written.
    #[inline]
    fn is_guarded(&self, page: u8, settings: Option<&Settings>, writes: bool) -> bool {
        if self.card.model == Model::UltralightC {
            let is_guarded = |(first, guards_reading): (u8, bool)| {
                (3..0x30).contains(&first) && first <= page && (writes || guards_reading) && !self.is_open
            };
            return page >= 44 && !writes || self.card.key_guards().is_some_and(is_guarded);
        }
        settings.is_some_and(|it| match self.sector {
            0 => {
                // An NTAG I2C Plus leaves the late locks and the registers of its session out.
                let is_free = self.card.model.is_plus() && (page > 0xEB || page == 0xE2);
                it.first_guarded <= page && !is_free && (writes || it.guards_reading) && !self.is_open
            }
            1 => it.closes_sector_1 || it.guards_sector_1 && !self.is_open,
            _ => false,
        })
    }

    fn terms<'s>(&self, settings: Option<&'s Settings>) -> Terms<'s> {
        let text = settings.and_then(|settings| self.text(settings));
        Terms { settings, hidden: self.card.model.hidden(), text }
    }

    /// What a reader sees at a place, if it may.
    fn show(&self, page: u8, terms: &Terms) -> Option<Page> {
        let at = self.page_at(page);
        if let (None, Some(memory)) = (at, &self.fast_memory)
            && page >= FAST_MEMORY
            && self.sector == 0
        {
            return Some(memory[usize::from(page - FAST_MEMORY)]);
        }
        let at = at.filter(|_| !self.is_guarded(page, terms.settings, false))?;
        if terms.hidden.contains(&at) {
            return Some([0; 4]);
        }
        let mut shown = self.card.page(at)?;
        if let Some(Text { place, from }) = &terms.text {
            for (at, byte) in (at * 4..).zip(&mut shown) {
                if place.contains(&at) {
                    *byte = self.letter(usize::from(at - place.start + from));
                }
            }
        }
        Some(shown)
    }

    fn text(&self, settings: &Settings) -> Option<Text> {
        let shows_counter = settings.counts_readings && (self.is_open || !settings.guards_counter);
        let end = self.card.model.user_pages()[0].end * 4;
        let start = u16::from(settings.mirror_page) * 4 + u16::from(settings.mirror_byte);
        // 14 digits of the number, an x, and 6 of the counter.
        let (from, to) = match settings.mirror {
            Mirror::Counter if shows_counter => (15, 21),
            Mirror::UidAndCounter if shows_counter && start + 21 <= end => (0, 21),
            Mirror::Uid | Mirror::UidAndCounter => (0, 14),
            Mirror::None | Mirror::Counter => return None,
        };
        let place = start..start + (to - from);
        (settings.mirror_page > 3 && place.end <= end).then_some(Text { place, from })
    }

    fn letter(&self, at: usize) -> u8 {
        let counter = self.card.counters[2].unwrap_or_default().to_be_bytes();
        let byte = match at {
            14 => return b'x',
            ..14 => self.card.identity.uid.bytes().get(at / 2).copied().unwrap_or_default(),
            _ => counter[(at - 15) / 2 + 1],
        };
        let is_high = at.is_multiple_of(2) == (at < 14);
        match if is_high { byte >> 4 } else { byte & 0xF } {
            digit @ 0..10 => b'0' + digit,
            digit => b'A' + digit - 10,
        }
    }

    fn read(&mut self, page: u8, answer: &mut Frame) -> Said {
        let settings = self.card.settings();
        let terms = self.terms(settings.as_ref());
        let Some(first) = self.show(page, &terms) else { return REFUSED };
        let mut pages = [0; 16];
        pages[..4].copy_from_slice(&first);
        let mut next = page.checked_add(1);
        for place in pages.as_chunks_mut().0.iter_mut().skip(1) {
            let shown = next.and_then(|at| self.show(at, &terms));
            let is_hole = self.card.model.has_sectors() && next.is_none_or(|at| self.page_at(at).is_none());
            *place = shown.or(is_hole.then_some([0; 4])).unwrap_or_else(|| {
                // It starts again after the last page that it may show.
                next = Some(0);
                self.show(0, &terms).unwrap_or_default()
            });
            next = next.and_then(|at| at.checked_add(1));
        }
        answer.put(&pages);
        self.count_reading(settings.as_ref());
        Said::This
    }

    fn read_many(&mut self, first: u8, last: u8, answer: &mut Frame) -> Said {
        let settings = self.card.settings();
        let terms = self.terms(settings.as_ref());
        let is_there = |page| self.show(page, &terms).is_some();
        if last < first || usize::from(last - first) >= PAGES_AT_ONCE || !is_there(first) || !is_there(last) {
            return REFUSED;
        }
        for page in first..=last {
            match self.show(page, &terms) {
                Some(shown) => answer.extend(&shown),
                None if self.page_at(page).is_none() => answer.extend(&[0; 4]),
                None => return REFUSED,
            }
        }
        self.count_reading(settings.as_ref());
        Said::This
    }

    fn count_reading(&mut self, settings: Option<&Settings>) {
        if settings.is_some_and(|settings| settings.counts_readings) && !self.has_counted {
            self.has_counted = true;
            self.add(2, 1);
        }
    }

    fn add(&mut self, at: u8, more: u32) -> bool {
        let Some(Some(counter)) = self.card.counters.get_mut(usize::from(at)) else { return false };
        // One from a file can be larger than any of a tag.
        let Some(sum) = counter.checked_add(more).filter(|sum| *sum <= MOST) else { return false };
        *counter = sum;
        self.has_changed |= more != 0;
        true
    }

    /// The page of the card, when a write to this one would do something.
    fn writable(&self, page: u8) -> Option<u16> {
        let model = self.card.model;
        let at = self.page_at(page)?;
        let settings = self.card.settings();
        let is_final = settings.is_some_and(|it| it.is_final)
            && model.settings().is_some_and(|first| (first..first + 2).contains(&at));
        let is_known = self.card.page(at).is_some() || self.is_open || model.hidden().contains(&at);
        let is_free = at > 1
            && is_known
            && !is_final
            && !self.is_guarded(page, settings.as_ref(), true)
            && !self.card.is_locked(at, u16::from(self.sector) << 8 | u16::from(page));
        is_free.then_some(at)
    }

    fn write(&mut self, page: u8, new: Page) -> bool {
        let Some(mut at) = self.writable(page) else { return false };
        let old = self.card.page(at).unwrap_or_default();
        let mut new = self.card.after_write(at, old, new);
        if self.card.model == Model::UltralightC && self.card.model.hidden().contains(&at) {
            // The tag has both halves of its key from the last byte to the first, and the card as people write it.
            at ^= 1;
            new.reverse();
        }
        self.has_changed |= self.card.page(at) != Some(new);
        self.card.set(at, new);
        true
    }

    fn check_password(&mut self, password: [u8; 4], answer: &mut Frame) -> Said {
        if self.card.model.settings().is_none() {
            return REFUSED;
        }
        self.heard = Some(password);
        let limit = match self.card.settings().map(|settings| settings.limit) {
            Some(Limit::After(limit)) => u32::from(limit),
            _ => u32::MAX,
        };
        if self.card.failed_logins >= limit {
            return Said::No(command::LOCKED);
        }
        let has_limit = limit != u32::MAX;
        match self.card.password() {
            Some((right, pack)) if right == password => {
                if has_limit && self.card.failed_logins != 0 {
                    (self.card.failed_logins, self.has_changed) = (0, true);
                }
                self.is_open = true;
                answer.extend(&pack);
                Said::This
            }
            _ if has_limit => {
                self.card.failed_logins += 1;
                self.has_changed = true;
                Said::No(if self.card.failed_logins >= limit { command::LOCKED } else { command::NO })
            }
            _ => REFUSED,
        }
    }

    fn start_proof(&mut self, answer: &mut Frame) -> Said {
        // Xorshift64. It only has to be another number each time.
        self.chance ^= self.chance << 13;
        self.chance ^= self.chance >> 7;
        self.chance ^= self.chance << 17;
        let number = self.chance.to_be_bytes();
        // A reader finds out by this command that it is an Ultralight C, so it has an answer without the key too.
        let mut sent = [0; 8];
        Tdes::new(&self.card.key().unwrap_or_default()).encrypt(&mut sent, &mut [number]);
        answer.push(command::MORE);
        answer.extend(&sent);
        self.doing = Doing::Proof { number, sent };
        Said::This
    }

    fn check_proof(&mut self, mut number: [u8; 8], mut sent: [u8; 8], proof: &[u8], answer: &mut Frame) -> Said {
        let (Some(key), &[command::MORE, ref proof @ ..]) = (self.card.key(), proof) else { return REFUSED };
        let (Ok(mut blocks), true) = (<[[u8; 8]; 2]>::try_from(proof.as_chunks().0), proof.len() == 16) else {
            return REFUSED;
        };
        let tdes = Tdes::new(&key);
        tdes.decrypt(&mut sent, &mut blocks);
        let [mut theirs, ours] = blocks;
        number.rotate_left(1);
        if ours != number {
            return REFUSED;
        }
        self.is_open = true;
        theirs.rotate_left(1);
        // The last block of the reader is before this one.
        tdes.encrypt(&mut sent, &mut [theirs]);
        answer.push(0);
        answer.extend(&sent);
        Said::This
    }

    fn go_on(&mut self, doing: Doing, frame: &[u8], answer: &mut Frame) -> Said {
        match (doing, frame) {
            (Doing::OldWrite(page), &[a, b, c, d, ..]) if frame.len() == 16 => yes_if(self.write(page, [a, b, c, d])),
            (Doing::Sector, &[sector, _, _, _]) if sector != 0xFF => {
                self.sector = sector;
                Said::Quietly
            }
            (Doing::Proof { number, sent }, proof) => self.check_proof(number, sent, proof, answer),
            _ => REFUSED,
        }
    }

    fn command(&mut self, command: &[u8], answer: &mut Frame) -> Said {
        let model = self.card.model;
        match *command {
            [command::READ, page] => self.read(page, answer),
            [command::FAST_READ, first, last] if model.has_version() => self.read_many(first, last, answer),
            [command::WRITE, page, a, b, c, d] => yes_if(self.write(page, [a, b, c, d])),
            [command::OLD_WRITE, page] if !model.has_sectors() => {
                let is_free = self.writable(page).is_some();
                self.doing = if is_free { Doing::OldWrite(page) } else { Doing::Nothing };
                yes_if(is_free)
            }
            [command::VERSION] if model.has_version() => {
                answer.extend(&self.card.version);
                Said::This
            }
            [command::SIGNATURE, _] if model.has_signature() => {
                answer.extend(&self.card.signature);
                Said::This
            }
            [command::PASSWORD, a, b, c, d] => self.check_password([a, b, c, d], answer),
            _ if command == command::KEY => match model {
                Model::UltralightC => self.start_proof(answer),
                _ => REFUSED,
            },
            _ if command == command::SECTOR => {
                self.doing = if model.has_sectors() { Doing::Sector } else { Doing::Nothing };
                yes_if(model.has_sectors())
            }
            [command::COUNTER, at] => {
                let is_shown = match model.counters() {
                    Counters::None => false,
                    Counters::Three => true,
                    Counters::Readings => {
                        let settings = self.card.settings();
                        let shows = |it: Settings| it.counts_readings && (self.is_open || !it.guards_counter);
                        at == 2 && settings.is_some_and(shows)
                    }
                };
                match self.card.counters.get(usize::from(at)) {
                    Some(Some(counter)) if is_shown => {
                        answer.extend(&counter.to_le_bytes()[..3]);
                        Said::This
                    }
                    _ => REFUSED,
                }
            }
            [command::ADD, at, low, middle, high, _] if model.counters() == Counters::Three => {
                yes_if(self.add(at, u32::from_le_bytes([low, middle, high, 0])))
            }
            [command::TEARING, at] => {
                let is_shown = model.counters() == Counters::Three || model.counters() == Counters::Readings && at == 2;
                match self.card.tearing.get(usize::from(at)) {
                    Some(flag) if is_shown => {
                        answer.push(flag.unwrap_or_default());
                        Said::This
                    }
                    _ => REFUSED,
                }
            }
            [command::VIRTUAL_CARD, ..] if command.len() == 21 && model.counters() == Counters::Three => {
                match self.card.settings() {
                    Some(settings) => {
                        answer.push(settings.virtual_card);
                        Said::This
                    }
                    None => Said::NoCommand,
                }
            }
            [command::FAST_WRITE, first, last, ref bytes @ ..] if model.is_plus() && bytes.len() == 64 => {
                let is_all = (first, last) == (FAST_MEMORY, 0xFF);
                self.fast_memory = is_all.then(|| bytes.as_chunks().0.try_into().ok()).flatten().or(self.fast_memory);
                yes_if(is_all)
            }
            _ => Said::NoCommand,
        }
    }
}

impl Tag for Emulated<'_> {
    fn chosen(&mut self, _: Chosen) {
        (self.doing, self.is_open, self.sector) = (Doing::Nothing, false, 0);
    }

    fn told(&mut self, told: Told<'_>, answer: &mut Frame) -> Reaction {
        // Whoever sent a frame that was damaged sends it again.
        let Told::Checked(frame) = told else { return Reaction::Silence };
        let said = match mem::take(&mut self.doing) {
            Doing::Nothing => self.command(frame, answer),
            doing => self.go_on(doing, frame, answer),
        };
        match said {
            Said::This => Reaction::ANSWER,
            Said::Quietly => Reaction::Silence,
            Said::Yes => {
                answer.push_bits(command::YES, 4);
                Reaction::Send { has_checksum: false, is_last: false }
            }
            Said::No(why) => {
                answer.clear();
                answer.push_bits(why, 4);
                Reaction::Send { has_checksum: false, is_last: true }
            }
            Said::NoCommand => Reaction::Sleep,
        }
    }

    fn stir(&mut self, random: u64) {
        self.chance = random | 1;
    }

    fn field_lost(&mut self) {
        self.has_counted = false;
    }
}
