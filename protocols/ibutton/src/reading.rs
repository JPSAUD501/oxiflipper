// SPDX-License-Identifier: GPL-3.0-only

use crate::exchange::rom;
use crate::{Answer, Dallas, Exchange, Job, Memory, Rom, Search, Speed, Step};

/// Reads a key of Dallas, with its memory.
///
/// A key is held to the contacts by hand, so it may be gone at any time. What was read until then stays, and when the
/// same key comes back, [`Host::again`](crate::Host::again) goes on from there.
#[derive(Debug)]
pub struct Reading<'a> {
    memory: &'a mut Memory,
    now: Now,
    /// The one to read, when it is not whichever is there.
    wanted: Option<Rom>,
    key: Option<Dallas>,
    /// More than one key is on the wire, so each command has to say which one it is for.
    is_crowded: bool,
    is_something_there: bool,
    speed: Speed,
    /// How much of the memory is certain.
    done: usize,
    /// Whether the page after that was already read once.
    is_second: bool,
    tries: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    Nothing,
    /// Something is on the wire that says no number. It holds the wire low, as a key of Cyfral or a piece of metal can,
    /// or it is a key that nothing is known of.
    Unknown,
    /// Something answers, but the check of its number is wrong. It is a bad contact, or a key that was made that way.
    /// Its memory was not read.
    Wrong(Rom),
    /// The key was taken away before all of its memory was read. [`Reading::read`] says how much there is.
    Part(Dallas),
    Whole(Dallas),
}

#[derive(Debug)]
enum Now {
    Searching(Search),
    ReadingRom(Exchange),
    /// Telling the key to go on at overdrive speed.
    Hurrying(Exchange),
    ReadingPage(Exchange),
}

const PAGE: usize = 32;
/// How often a page that comes out different each time is read before giving up on it.
const TRIES: u8 = 5;

impl<'a> Reading<'a> {
    pub const fn new(memory: &'a mut Memory) -> Self {
        Self {
            memory,
            now: Now::Searching(Search::new()),
            wanted: None,
            key: None,
            is_crowded: false,
            is_something_there: false,
            speed: Speed::Regular,
            done: 0,
            is_second: false,
            tries: 0,
        }
    }

    /// Reads this one of several keys, whose number a [`Search`] found. It has to be there before and after: when others
    /// are on the wire and this one is not, nothing tells its silence from a memory full of ones.
    pub const fn of(rom: Rom, memory: &'a mut Memory) -> Self {
        Self { wanted: Some(rom), is_crowded: true, ..Self::new(memory) }
    }

    /// Goes on with a key of which so much was [read](Self::read) before into the same memory.
    pub const fn after(self, key: Dallas, read: usize) -> Self {
        Self { key: Some(key), done: read, ..self }
    }

    /// The key that is being read, as soon as its number is known.
    pub const fn key(&self) -> Option<Dallas> {
        self.key
    }

    /// How many bytes of its memory are certain by now.
    pub const fn read(&self) -> usize {
        self.done
    }

    /// Whether there are more keys on the wire. The one that is read is the first that a search finds.
    pub const fn is_crowded(&self) -> bool {
        self.is_crowded
    }

    fn total(&self) -> usize {
        self.key.and_then(|key| key.model.memory()).map_or(0, |(_, size)| size)
    }

    const fn no_number(&self) -> Step<Found> {
        Step::Done(if self.is_something_there { Found::Unknown } else { Found::Nothing })
    }

    fn identified(&mut self, rom: Rom) -> Step<Found> {
        // The check of nothing but zeros is a zero too. That is a wire that something holds low, and no key.
        if rom == Rom([0; 8]) {
            return self.no_number();
        }
        let key = Dallas::of(rom);
        if self.key != Some(key) {
            self.key = Some(key);
            self.done = 0;
        }
        self.new_page();
        self.speed = Speed::Regular;
        if key.model.has_overdrive() {
            self.now = Now::Hurrying(Exchange::hurry());
            return self.begin_exchange();
        }
        self.page(key)
    }

    fn page(&mut self, key: Dallas) -> Step<Found> {
        if self.done == self.total() {
            return Step::Done(Found::Whole(key));
        }
        let to = self.is_crowded.then_some(key.rom);
        self.now = Now::ReadingPage(Exchange::new(self.speed).to(to).read_memory(key.model, self.done, PAGE));
        self.begin_exchange()
    }

    const fn new_page(&mut self) {
        self.is_second = false;
        self.tries = 0;
    }

    /// Gives up, or goes on at the speed that every wire can take.
    fn trouble(&mut self, key: Dallas) -> Step<Found> {
        if self.speed == Speed::Regular {
            return Step::Done(Found::Part(key));
        }
        self.speed = Speed::Regular;
        self.new_page();
        self.page(key)
    }

    fn read_page(&mut self, key: Dallas, got: &[u8; Exchange::LONGEST]) -> Step<Found> {
        let page = &mut self.memory[self.done..self.done + PAGE];
        if self.is_second && *page == got[..PAGE] {
            self.done += PAGE;
            self.new_page();
            return self.page(key);
        }
        page.copy_from_slice(&got[..PAGE]);
        self.is_second = true;
        self.tries += 1;
        if self.tries == TRIES { self.trouble(key) } else { self.page(key) }
    }

    fn begin_exchange(&mut self) -> Step<Found> {
        match &mut self.now {
            Now::Searching(_) => self.no_number(),
            Now::ReadingRom(exchange) | Now::Hurrying(exchange) | Now::ReadingPage(exchange) => {
                let step = exchange.begin();
                self.said(step)
            }
        }
    }

    /// What follows from a step of an [`Exchange`].
    fn said(&mut self, step: Step<<Exchange as Job>::Outcome>) -> Step<Found> {
        let got = match step {
            Step::Do(op) => return Step::Do(op),
            Step::Done(got) => got,
        };
        match (&self.now, self.key, got) {
            (Now::ReadingRom(_), _, Some(got)) => match rom(&got) {
                Rom([0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]) => self.no_number(),
                rom if rom.is_right() => self.identified(rom),
                rom => Step::Done(Found::Wrong(rom)),
            },
            (Now::Hurrying(_), Some(key), Some(_)) => {
                self.speed = Speed::Overdrive;
                self.page(key)
            }
            (Now::ReadingPage(_), Some(key), Some(got)) => self.read_page(key, &got),
            (Now::ReadingPage(_), Some(key), None) => self.trouble(key),
            (Now::Hurrying(_), Some(key), None) => Step::Done(Found::Part(key)),
            _ => self.no_number(),
        }
    }
}

impl Job for Reading<'_> {
    type Outcome = Found;

    fn begin(&mut self) -> Step<Found> {
        if self.done == self.total() {
            self.key = None;
            self.done = 0;
        }
        self.is_something_there = false;
        if let Some(rom) = self.wanted {
            return self.identified(rom);
        }
        let mut search = Search::new();
        let step = search.begin();
        self.now = Now::Searching(search);
        match step {
            Step::Do(op) => Step::Do(op),
            Step::Done(_) => self.no_number(),
        }
    }

    fn go_on(&mut self, answer: Answer) -> Step<Found> {
        self.is_something_there |= matches!(answer, Answer::Present(true) | Answer::Held);
        match &mut self.now {
            Now::Searching(search) => match search.go_on(answer) {
                Step::Do(op) => Step::Do(op),
                Step::Done(Some(rom)) if rom.is_right() => {
                    self.is_crowded = search.has_more();
                    self.identified(rom)
                }
                // Not every key knows how to be searched for, but each one can say its number when it is alone.
                Step::Done(_) => {
                    self.is_crowded = false;
                    self.now = Now::ReadingRom(Exchange::read_rom(Speed::Regular));
                    self.begin_exchange()
                }
            },
            Now::ReadingRom(exchange) | Now::Hurrying(exchange) | Now::ReadingPage(exchange) => {
                let step = exchange.go_on(answer);
                self.said(step)
            }
        }
    }
}
