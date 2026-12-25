// SPDX-License-Identifier: GPL-3.0-only

use std::ops::Range;

use oxiflipper_nfc::Checksum;
use oxiflipper_ultralight::{Card, Counters, Mirror, Model, Settings};

use super::{OurCard, a_card, file, loaded, page, talk, text};
use crate::chance::Chance;
use crate::nfc_base::{hex, unhex};
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

/// Any frames, to our card and to Momentum's. After the first difference the two are not at the same place any more, so the
/// conversation ends there. When there is none, both have to have the same card at the end.
pub fn any_frames(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("Any frames to both cards");
    for at in 0..count {
        let model = Model::ALL[at % Model::ALL.len()];
        let mut card = a_card(chance, model);
        let before = file(&card);
        let words = some_frames(chance, &card).join(" ");
        let theirs = match oracle.ask(&format!("nfc-ultralight card {before} {words}")) {
            Ok(theirs) => theirs,
            Err(Crash(place)) => {
                let why = why_it_stops(oracle, &before, &words);
                tally.differ(&format!("a conversation stops at {place}"), why, || {
                    format!("{words} with {}", about(&card))
                });
                continue;
            }
        };
        let about = about(&card);
        let mut ours = OurCard::new(&mut card);
        let mut so_far = SoFar::default();
        let mut lines = talk(&theirs).into_iter().peekable();
        let mut is_same = true;
        while let Some(line) = lines.next() {
            let Some(question) = line.strip_prefix("reader ") else {
                so_far.feels(line);
                ours.feels(line);
                continue;
            };
            let _ = lines.next_if(|line| line.starts_with("password "));
            if question.contains('/') {
                continue;
            }
            let sent = unhex(question);
            let (command, checksum) = sent.split_at(sent.len().saturating_sub(2));
            let is_damaged = Checksum::A.of(command) != *checksum;
            let answer = lines.next_if(|line| line.starts_with("card ")).map(|line| &line[5..]);
            let why = so_far.why(command, ours.card());
            let said = ours.hears(question);
            let what = name(command);
            let is_silent = said.is_none() && answer.is_none();
            if so_far.is_asleep && is_silent {
                continue;
            }
            if is_damaged && is_silent {
                tally.differ(
                    "a damaged frame",
                    Some("Momentum's card falls asleep, and ours waits to hear it again"),
                    || question.to_owned(),
                );
                // To wake it is what a reader does with such a card, so both go on from there.
                while lines.next_if(|line| !["wake", "off"].contains(line)).is_some() {}
                so_far = SoFar { stored: so_far.stored, ..SoFar::default() };
                continue;
            }
            // Of Momentum's generator and of ours. The key it is made with is the same when the proof is right.
            let is_new = |said: Option<&str>| said.is_some_and(|said| said.len() == 22 && said.starts_with("AF"));
            if said.as_deref() == answer || is_new(said.as_deref()) && is_new(answer) {
                tally.same(format!("{what}: {}", if answer.is_some() { "the same answer" } else { "both silent" }));
                so_far.goes_on(command, why, said.as_deref());
                continue;
            }
            tally.differ(what, why, || {
                format!("{model:?} {question}: ours {said:?}, theirs {answer:?}, in {words} with {about}")
            });
            is_same = false;
            break;
        }
        if is_same {
            let theirs = theirs["saved"].as_str().expect("the card is saved");
            let ours = text(ours.card());
            match ours == theirs {
                true => tally.same("the card after it: the same file"),
                false => tally.differ("the card after it", so_far.stored, || {
                    let lines = ours.lines().zip(theirs.lines()).filter(|(ours, theirs)| ours != theirs);
                    format!("{model:?} {:?}, in {words} with {about}", lines.collect::<Vec<_>>())
                }),
            }
        }
    }
    tally
}

/// The word that stopped Momentum's card is the first one that it can not be asked with.
fn why_it_stops(oracle: &mut Oracle, card: &str, words: &str) -> Option<&'static str> {
    let words: Vec<_> = words.split(' ').collect();
    // From the start, because a card that never ends takes long to find out.
    let until = |count: usize| {
        let answer = oracle.ask(&format!("nfc-ultralight card {card} {}", words[..count].join(" "))).ok()?;
        Some(loaded(answer["saved"].as_str().expect("the card is saved")))
    };
    let (count, card) = (0..words.len()).map_while(until).enumerate().last()?;
    match unhex(words[count].trim_start_matches('+'))[..] {
        [0x1A, second] if second != 0 && card.model() != Model::UltralightC => {
            Some("it looks for a key that this tag does not have")
        }
        [0x3A, first, last] if last.saturating_sub(first) >= 64 => Some("it has no room for so many pages at once"),
        [0x30, _] | [0x3A, _, _] if never_ends(&card) => Some("its search for the place of the mirror never ends"),
        _ => None,
    }
}

/// The mirror of both, too near to the end for both but not for the number of the card alone.
fn never_ends(card: &Card) -> bool {
    let end = card.model().user_pages()[0].end;
    card.settings().is_some_and(|it| {
        card.model().counters() == Counters::Readings
            && it.mirror == Mirror::UidAndCounter
            && it.counts_readings
            && u16::from(it.mirror_page) > end - 4
    })
}

/// What a conversation needs to be judged by, taken from the frames and from what the card is set to.
#[derive(Default)]
struct SoFar {
    /// Where the card is that forgets it when it wakes up.
    sector: u8,
    /// Where Momentum's card is.
    their_sector: u8,
    is_choosing_sector: bool,
    is_asleep: bool,
    has_fast_memory: bool,
    /// Why the two cards can be another one at the end.
    stored: Option<&'static str>,
}

impl SoFar {
    fn feels(&mut self, line: &str) {
        match line {
            "wake" => (self.sector, self.is_choosing_sector, self.is_asleep) = (0, false, false),
            "asleep" => self.is_asleep = true,
            "off" => (self.sector, self.their_sector, self.is_choosing_sector) = (0, 0, false),
            _ => {}
        }
    }

    fn goes_on(&mut self, command: &[u8], why: Option<&'static str>, answer: Option<&str>) {
        let is_yes = answer == Some("0A/4");
        match *command {
            [sector, _, _, _] if self.is_choosing_sector && answer.is_none() => {
                (self.sector, self.their_sector) = (sector, sector);
            }
            [0x50, 0] => self.their_sector = 0,
            [0xA6, ..] if is_yes => self.has_fast_memory = true,
            [0xA2 | 0xA0, ..] if is_yes => self.stored = self.stored.or(why),
            _ => {}
        }
        self.is_choosing_sector = is_yes && command.first() == Some(&0xC2);
    }

    /// Why Momentum's card does another thing with this frame. The first reason that is true for it is the one.
    fn why(&self, command: &[u8], card: &Card) -> Option<&'static str> {
        let model = card.model();
        let settings = card.settings();
        let (pages, writes) = match *command {
            [0x30, first] => (u16::from(first)..u16::from(first) + 4, false),
            [0x3A, first, last] => (u16::from(first)..u16::from(last) + 1, false),
            [0xA2, first, ..] if command.len() == 6 => (u16::from(first)..u16::from(first) + 1, true),
            [0xA0, first] => (u16::from(first)..u16::from(first) + 1, true),
            [0xA5, at, ..] if card.counters.get(usize::from(at)) == Some(&Some(0xFF_FFFF)) => {
                return Some("it has no answer when the counter is full");
            }
            [0xC2, last] if last != 0xFF => return Some("it takes any second byte"),
            [0x1A, last] if last != 0 => return Some("it takes any second byte"),
            _ => return None,
        };
        let touches = |some: Range<u16>| pages.start < some.end && some.start < pages.end;
        let guards = |it: &Settings| u16::from(it.first_guarded) < pages.end && (writes || it.guards_reading);
        let has = |what: fn(&Settings) -> bool| settings.as_ref().is_some_and(what);

        if self.sector != self.their_sector {
            return Some("it is still in the sector from before it slept");
        }
        if !model.has_sectors() && pages.start == model.pages() {
            return Some("it takes the page after its last one for one of its own");
        }
        if model == Model::UltralightC {
            let is_open_to_read = card.page(43).is_some_and(|page| page[0] & 1 != 0);
            if writes && touches(44..48) {
                return Some("it never lets the key be written");
            }
            if !writes && is_open_to_read && card.page(42).is_some_and(|page| u16::from(page[0]) < pages.end) {
                return Some("it keeps pages from being read that are only guarded from writing");
            }
        }
        if writes && matches!(model, Model::UltralightC | Model::Ntag203) && pages.start >= 16 {
            return Some("it has the lock bits of another model");
        }
        if !model.is_plus() && model.has_sectors() {
            let registers = match (model, self.sector) {
                (Model::NtagI2c1k, 0) => 0xE3..0x100,
                (Model::NtagI2c2k, 1) => 0xE1..0x100,
                (_, 3) => 0..0x100,
                _ => 0..0,
            };
            if touches(registers) {
                return Some("it has the registers on other pages than the ones they are read to");
            }
        }
        if model.is_plus() && self.sector == 0 && self.has_fast_memory && touches(0xF0..0x100) {
            return Some("it throws the fast memory away");
        }
        if model.is_plus() && self.sector == 0 && command[0] == 0x3A && pages.start < 0xEA && pages.end > 0xEA {
            return Some("it does not give what is on both sides of a hole");
        }
        if model.is_plus() && self.sector == 0 && has(|it| it.first_guarded != 0xFF) && touches(0xE2..0xF0) {
            return Some("it guards the late locks and the registers, which the tag leaves out");
        }
        if model.is_plus() && self.sector == 1 {
            if !writes && touches(model.hidden()) {
                return Some("it hides the pages of the password in the second sector too");
            }
            if has(|it| it.closes_sector_1 || it.guards_sector_1) {
                return Some("it leaves out what the tag says about its second sector");
            }
            if settings.as_ref().is_some_and(guards) {
                return Some("it guards the second sector like the first");
            }
        }
        if model.is_plus() && writes && card.page(228).is_some_and(|page| page[0] & 0x40 != 0) && touches(0xE8..0xEA) {
            return Some("it makes pages final by a bit that means nothing in this tag");
        }
        if writes && self.sector != 0 && pages.end <= 16 {
            return Some("it locks the first pages of every sector");
        }
        if !writes && settings.as_ref().is_some_and(guards) && touches(model.hidden()) {
            return Some("it goes on over the password where the guarded pages have begun");
        }
        if !writes && settings.as_ref().is_some_and(guards) && has(|it| it.first_guarded < 3) {
            return Some("it starts again with the first pages, guarded or not");
        }
        if command[0] == 0x3A && settings.as_ref().is_some_and(guards) {
            return Some("it gives the first pages instead of the guarded ones in between");
        }
        // What it kept before is not what we did.
        self.stored
    }
}

/// What decides how a tag answers.
fn about(card: &Card) -> String {
    let locks = card.page(2).map(|page| hex(&page[2..]));
    let first = card.model().settings().unwrap_or(41);
    let late: Vec<String> = (first - 1..first + 2).filter_map(|at| card.page(at)).map(|page| hex(&page)).collect();
    format!("locks {locks:?}, pages from {}: {late:?}, {:?}", first - 1, card.settings())
}

fn name(command: &[u8]) -> &'static str {
    match (command.first().copied().unwrap_or_default(), command.len()) {
        (0x30, 2) => "READ",
        (0x3A, 3) => "FAST_READ",
        (0xA2, 6) => "WRITE",
        (0xA0, 2) => "the older WRITE",
        (0x60, 1) => "GET_VERSION",
        (0x3C, 2) => "READ_SIG",
        (0x39, 2) => "READ_CNT",
        (0xA5, 6) => "INCR_CNT",
        (0x3E, 2) => "CHECK_TEARING",
        (0x1B, 5) => "PWD_AUTH",
        (0x1A, 2) => "AUTHENTICATE",
        (0xC2, 2) => "SECTOR_SELECT",
        (0x4B, 21) => "VCSL",
        (0xA6, 67) => "FAST_WRITE",
        (0x50, 2) => "go to sleep",
        (_, 4) => "4 bytes",
        (_, 16) => "16 bytes",
        _ => "something else",
    }
}

/// As the oracle takes them: most get their checksum there.
fn some_frames(chance: &mut Chance, card: &Card) -> Vec<String> {
    let model = card.model();
    let mut words = Vec::new();
    for _ in 0..1 + chance.below(10) {
        let at = |chance: &mut Chance| {
            if chance.one_in(6) { chance.byte() } else { chance.below(usize::from(model.pages().min(256)) + 1) as u8 }
        };
        let first = at(chance);
        let [a, b, c, d] = page(chance);
        match chance.below(20) {
            0..=4 => words.push(vec![0x30, first]),
            5 | 6 => words.push(vec![0x3A, first, first.saturating_add(chance.below(20) as u8)]),
            7..=9 => words.push(vec![0xA2, first, a, b, c, d]),
            10 => {
                words.push(vec![0xA0, first]);
                words.push([page(chance), page(chance), page(chance), page(chance)].concat());
            }
            11 | 12 => {
                let password = card.password().map_or([a, b, c, d], |(password, _)| password);
                let password = if chance.one_in(3) { [a, b, c, d] } else { password };
                words.push([&[0x1B][..], &password].concat());
            }
            13 => {
                words.push(vec![0xC2, 0xFF]);
                words.push(vec![chance.pick(&[0, 1, 1, 1, 2, 3, 3, 0xFF]), 0, 0, 0]);
            }
            14 => words.push(vec![0x39, chance.pick(&[0, 1, 2, 2, 3])]),
            15 => words.push(vec![0xA5, chance.pick(&[0, 1, 2, 3]), chance.pick(&[0, 1, 2, 200]), 0, 0, 0]),
            16 => words.push(vec![0x3E, chance.pick(&[0, 1, 2, 2, 3])]),
            17 => words.push(chance.pick(&[&[0x60][..], &[0x3C, 0], &[0x1A, 0], &[0x50, 0], &[0x3C, 1]]).to_vec()),
            18 => {
                let more = chance.bytes(66);
                let start = if chance.one_in(2) { [0xA6, 0xF0, 0xFF] } else { [0xA6, a, b] };
                let command =
                    if chance.one_in(2) { [&start[..], &more[..64]].concat() } else { [&[0x4B], &more[..20]].concat() };
                words.push(command);
            }
            _ => {
                let length = 1 + chance.below(8);
                words.push(chance.bytes(length));
            }
        }
    }
    let mut frames = Vec::new();
    for word in words {
        if chance.one_in(12) {
            frames.push(chance.pick(&["52/7 wake", "off wake"]).to_owned());
        }
        let checked = if chance.one_in(25) { "" } else { "+" };
        frames.push(format!("{checked}{}", hex(&word)));
    }
    frames
}
