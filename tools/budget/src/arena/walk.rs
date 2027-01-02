// SPDX-License-Identifier: GPL-3.0-only

//! Opens one thing after another, for a long time and in any order, while a program comes and goes and other things last.
//! It does what the shell and the arena do, and what has room with nothing there before has to have it each time.

use std::collections::BTreeMap;

use oxiflipper_modules::{ALIGN, BESIDE};

use super::Arena;
use super::place::{Ask, Block, NoRoom, Stage};
use super::recipes::Open;

/// How often everything is opened.
const ROUNDS: usize = 20;

/// What lasts, each with how many of eight things that open it is there for.
pub struct Lasts {
    pub asks: Vec<Ask>,
    pub often: u32,
}

/// What did not open, although it does with nothing there before.
pub struct Trouble {
    pub lacks: NoRoom,
    /// What was open before it.
    pub after: String,
}

/// What came of it.
pub struct Walked {
    pub opened: usize,
    /// The worst of each, by its name.
    pub troubles: BTreeMap<String, Trouble>,
}

/// What is open.
#[derive(Default)]
struct There {
    name: String,
    room: Vec<Block>,
    code: Option<Block>,
    work: Vec<Block>,
}

struct Walk<'a> {
    arena: &'a Arena,
    lasts: &'a [Lasts],
    stage: Stage,
    there: There,
    /// The area under that, which waits for it.
    under: Vec<Block>,
    program: Option<Block>,
    lasting: Vec<Vec<Block>>,
}

/// The same numbers each time.
struct Random(u32);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % count
    }

    fn is_one_of(&mut self, count: u32, all: usize) -> bool {
        self.below(all) < count as usize
    }

    fn mix<T>(&mut self, all: &mut [T]) {
        for at in (1..all.len()).rev() {
            all.swap(at, self.below(at + 1));
        }
    }
}

/// How the next one opens.
#[derive(Clone, Copy)]
struct Way {
    /// What was open waits under it.
    is_over: bool,
    /// The work of that one still ends meanwhile.
    is_ending: bool,
}

pub fn walk(arena: &Arena, all: &[&Open], lasts: &[Lasts]) -> Walked {
    let mut random = Random(0x6f78_6921);
    let mut walk = Walk::begin(arena, lasts);
    let mut order: Vec<_> = all.iter().collect();
    let mut walked = Walked { opened: 0, troubles: BTreeMap::new() };
    for _ in 0..ROUNDS {
        random.mix(&mut order);
        for open in &order {
            let way = Way { is_over: random.is_one_of(1, 2), is_ending: random.is_one_of(1, 2) };
            walk.changes_program(random.is_one_of(1, 4));
            let after = walk.there.name.clone();
            let came = walk.opens(open, way);
            walked.opened += 1;
            if let Err(lacks) = came
                && walk.fits_alone(open)
            {
                let is_worst = walked.troubles.get(&open.name).is_none_or(|before| before.lacks.lacks < lacks.lacks);
                if is_worst {
                    walked.troubles.insert(open.name.clone(), Trouble { lacks, after });
                }
            }
            walk.changes_program(random.is_one_of(1, 4));
            walk.changes_lasting(&mut random);
        }
    }
    walked
}

impl<'a> Walk<'a> {
    fn begin(arena: &'a Arena, lasts: &'a [Lasts]) -> Self {
        let mut stage = Stage::new(arena.facts.arena.clone());
        // The device does not start without it.
        let _ = stage.take_all(&arena.always, &mut Vec::new());
        let lasting = lasts.iter().map(|_| Vec::new()).collect();
        Self { arena, lasts, stage, there: There::default(), under: Vec::new(), program: None, lasting }
    }

    /// Whether it opens with what lasts now, and with nothing else there before.
    fn fits_alone(&self, open: &Open) -> bool {
        let mut alone = Self::begin(self.arena, self.lasts);
        alone.changes_program(self.program.is_some());
        for (at, _) in self.lasting.iter().enumerate().filter(|(_, blocks)| !blocks.is_empty()) {
            alone.begins(at);
        }
        alone.opens(open, Way { is_over: false, is_ending: false }).is_ok()
    }

    fn changes_program(&mut self, is_there: bool) {
        match (&self.program, is_there) {
            (None, true) => self.program = self.stage.take(&self.arena.console).ok(),
            (Some(_), false) => self.ends_program(),
            _ => {}
        }
    }

    fn ends_program(&mut self) {
        if let Some(program) = self.program.take() {
            self.stage.give_back(program);
        }
    }

    fn changes_lasting(&mut self, random: &mut Random) {
        for (at, lasts) in self.lasts.iter().enumerate() {
            let is_wanted = random.is_one_of(lasts.often, 8);
            if is_wanted == self.lasting[at].is_empty() {
                self.stage.give_all_back(&mut self.lasting[at]);
                if is_wanted {
                    self.begins(at);
                }
            }
        }
    }

    /// Without room for all of it there is none of it, and the person hears that.
    fn begins(&mut self, at: usize) {
        let blocks = &mut self.lasting[at];
        if self.stage.take_all(&self.lasts[at].asks, blocks).is_err() {
            self.stage.give_all_back(blocks);
        }
    }

    /// As `System::make` and `Foreman::begin`: the room, the code, and then one work after the other.
    fn opens(&mut self, open: &Open, way: Way) -> Result<(), NoRoom> {
        if open.has_cable {
            self.ends_program();
        }
        let There { mut room, code, mut work, .. } = std::mem::take(&mut self.there);
        self.stage.give_all_back(&mut self.under);
        if way.is_over {
            self.under = room;
        } else {
            self.stage.give_all_back(&mut room);
        }
        let mut ends = Some((code, std::mem::take(&mut work)));
        if !way.is_ending {
            self.ends(&mut ends);
        }
        self.there.name.clone_from(&open.name);
        // Its code is always there because this takes all that there is, so nothing waits under it.
        if open.code.is_none() {
            self.stage.give_all_back(&mut self.under);
        }
        loop {
            let came = self.makes(open);
            if came.is_ok() && self.stage.widest(ALIGN) >= BESIDE {
                break;
            }
            // The area under it goes first, and then what still ends is waited for.
            if self.under.is_empty() && ends.is_none() {
                came?;
                break;
            }
            self.stage.give_all_back(&mut self.there.room);
            if let Some(code) = self.there.code.take() {
                self.stage.leave(code);
            }
            if self.under.is_empty() { self.ends(&mut ends) } else { self.stage.give_all_back(&mut self.under) }
        }
        // As `System::is_clear`.
        self.ends(&mut ends);
        self.stage.rise(&self.there.room);
        self.stage.take_all(&open.work, &mut self.there.work)?;
        let mut lock = Vec::new();
        let came = self.stage.take_all(&self.arena.lock, &mut lock);
        self.stage.give_all_back(&mut lock);
        came?;
        self.stage.leaves(open.needs)
    }

    fn makes(&mut self, open: &Open) -> Result<(), NoRoom> {
        self.stage.take_all(&open.room, &mut self.there.room)?;
        self.stage.forget();
        self.there.code = open.code.as_ref().map(|code| self.stage.take(code)).transpose()?;
        Ok(())
    }

    fn ends(&mut self, ends: &mut Option<(Option<Block>, Vec<Block>)>) {
        if let Some((code, mut work)) = ends.take() {
            self.stage.give_all_back(&mut work);
            if let Some(code) = code {
                self.stage.leave(code);
            }
        }
    }
}
