// SPDX-License-Identifier: GPL-3.0-only

use core::mem::replace;

use crate::instruction::{self, Batch, answer};
use crate::{Chip, Fault, Fuse, Fuses, Step};

/// How many times the fuses are read until two in a row are the same.
const ATTEMPTS: u8 = 10;
/// In milliseconds. Datasheets have 4.5 ms.
const PATIENCE: u8 = 30;

/// Reads the fuses that a chip has, each twice.
#[derive(Clone, Debug)]
pub struct ReadFuses {
    chip: Chip,
    attempt: u8,
    is_asked: bool,
    batch: Batch,
    result: Option<Result<Fuses, Fault>>,
}

/// Writes the fuses that should be something else than they are. The others stay.
#[derive(Clone, Debug)]
pub struct WriteFuses {
    /// What is left to do. The first of them is written now.
    left: Fuses,
    waited: u8,
    next: Writing,
    is_asked: bool,
    batch: Batch,
    result: Result<(), Fault>,
}

#[derive(Clone, Copy, Debug)]
enum Writing {
    Write,
    Rest,
    Check,
    Over,
}

impl ReadFuses {
    pub fn new(chip: &Chip) -> Self {
        let mut batch = Batch::new();
        batch.fill(which(chip).flat_map(|fuse| [instruction::read_fuse(fuse); 2]));
        let result = which(chip).next().is_none().then_some(Ok(Fuses::default()));
        Self { chip: *chip, attempt: 0, is_asked: false, batch, result }
    }

    pub fn step(&mut self, heard: &[u8]) -> Step<'_, Result<Fuses, Fault>> {
        if replace(&mut self.is_asked, true) && self.result.is_none() {
            self.attempt += 1;
            let mut fuses = Fuses::default();
            let is_steady = which(&self.chip).enumerate().fold(true, |is_steady, (at, fuse)| {
                let value = answer(heard, 2 * at);
                fuses.set(fuse, value);
                is_steady && value == answer(heard, 2 * at + 1)
            });
            self.result = match is_steady {
                true => Some(Ok(fuses)),
                false if self.attempt == ATTEMPTS => Some(Err(Fault::Unsteady)),
                false => None,
            };
        }
        self.result.map_or(Step::Exchange(self.batch.bytes()), Step::Done)
    }
}

impl WriteFuses {
    /// `now` is what [`ReadFuses`] found, and `wanted` can have only some of them, such as all but the lock bits.
    pub fn new(chip: &Chip, now: &Fuses, wanted: &Fuses) -> Self {
        let mut left = Fuses::default();
        for (fuse, value) in wanted.iter().filter(|(fuse, value)| chip.has(*fuse) && now.get(*fuse) != Some(*value)) {
            left.set(fuse, value);
        }
        let mut write =
            Self { left, waited: 0, next: Writing::Over, is_asked: false, batch: Batch::new(), result: Ok(()) };
        write.next = write.go_on();
        write
    }

    pub fn step(&mut self, heard: &[u8]) -> Step<'_, Result<(), Fault>> {
        if replace(&mut self.is_asked, true) {
            self.next = self.hear(heard);
        }
        match self.next {
            Writing::Write | Writing::Check => Step::Exchange(self.batch.bytes()),
            Writing::Rest => Step::Wait(5),
            Writing::Over => Step::Done(self.result),
        }
    }

    fn hear(&mut self, heard: &[u8]) -> Writing {
        let Some((fuse, value)) = self.left.iter().next() else { return Writing::Over };
        match self.next {
            Writing::Write => Writing::Rest,
            Writing::Rest => {
                self.waited += 5;
                self.batch.fill([instruction::read_fuse(fuse)]);
                Writing::Check
            }
            Writing::Check => match answer(heard, 0) {
                found if found == value => {
                    self.left.clear(fuse);
                    self.go_on()
                }
                _ if self.waited < PATIENCE => Writing::Rest,
                // Nothing more is written, and above all not the lock bits, which would keep the others as they are.
                found => {
                    self.result = Err(Fault::Unset { fuse, found });
                    Writing::Over
                }
            },
            Writing::Over => Writing::Over,
        }
    }

    fn go_on(&mut self) -> Writing {
        let Some((fuse, value)) = self.left.iter().next() else { return Writing::Over };
        self.waited = 0;
        self.batch.fill([instruction::write_fuse(fuse, value)]);
        Writing::Write
    }
}

fn which(chip: &Chip) -> impl Iterator<Item = Fuse> {
    Fuse::ALL.into_iter().filter(|fuse| chip.has(*fuse))
}
