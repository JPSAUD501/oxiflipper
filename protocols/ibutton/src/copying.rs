// SPDX-License-Identifier: GPL-3.0-only

use crate::exchange::{READ_MEMORY, rom};
use crate::{Answer, Dallas, Exchange, Image, Job, Key, Model, Rom, Speed, Step};

/// Writes the memory of a key into another key of the same model. The other one keeps its own number, because that was
/// made in the factory, and by that it is known: whatever else is held to the contacts is not touched.
///
/// Each part is read first, and only written when it is not already there. So what is said to be written was read back
/// from the memory itself. When the key was gone and is back, [`Host::again`](crate::Host::again) goes on from there.
#[derive(Debug)]
pub struct Copying<'a> {
    model: Model,
    memory: &'a [u8],
    /// The number of the other key.
    over: Rom,
    speed: Speed,
    /// How much of it is in the other key by now.
    done: usize,
    tries: u8,
    now: Now,
    exchange: Exchange,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Copied {
    /// No key, or none whose number came whole.
    Nothing,
    /// This is another key, and it was left as it is.
    Other(Rom),
    /// The key was taken away before the end. [`Copying::written`] says how much of the memory it has.
    Part,
    /// The key is there and does not take it.
    Refused,
    Whole,
}

#[derive(Clone, Copy, Debug)]
enum Now {
    Identifying,
    Hurrying,
    /// Whether the memory already has the next part.
    Checking,
    /// Giving it to the scratchpad, from where the key takes it.
    Handing,
    /// What the scratchpad says that it has.
    Asking,
    /// Having it copied, with the pattern that says that this is meant.
    Keeping(Pattern),
}

/// The bytes of it, and how many there are.
type Pattern = ([u8; 3], usize);

/// How often a part is written that is not there afterwards.
const TRIES: u8 = 3;

const WRITE_SCRATCH: u8 = 0x0F;
const READ_SCRATCH: u8 = 0xAA;
const COPY_SCRATCH: u8 = 0x55;
/// What a DS1971 wants to hear before it copies. The others want where it goes and where it ends, as they said it.
const REALLY: Pattern = ([0xA5, 0, 0], 1);

impl<'a> Copying<'a> {
    /// Over the memory of the key with this number. None for a key that has no memory, and when the other one is of
    /// another model.
    pub fn new(image: Image<'a>, over: Rom) -> Option<Self> {
        let (Key::Dallas(Dallas { model, .. }), [_, ..]) = (image.key(), image.memory()) else { return None };
        // A family that is not known here may still be a memory of the same kind.
        let other = Model::of_family(over.family());
        (other == model || other == Model::Generic).then_some(Self {
            model,
            memory: image.memory(),
            over,
            speed: Speed::Regular,
            done: 0,
            tries: 0,
            now: Now::Identifying,
            exchange: Exchange::read_rom(Speed::Regular),
        })
    }

    /// Goes on where so much was [written](Self::written) before.
    pub const fn after(self, written: usize) -> Self {
        Self { done: written, ..self }
    }

    /// How many bytes of the memory the other key has by now, from the start on.
    pub const fn written(&self) -> usize {
        self.done
    }

    /// How much goes through the scratchpad at once. For a DS1992, upstream uses four of its bytes.
    const fn part(&self) -> usize {
        match self.model {
            Model::Ds1992 => 4,
            _ => 32,
        }
    }

    /// How long the key needs to copy its scratchpad. The first datasheet of the DS2430A asks for 100 ms for its EEPROM,
    /// and later ones for 10 ms. The others take 30 us.
    const fn patience(&self) -> u32 {
        match self.model {
            Model::Ds1971 => 100_000,
            _ => 100,
        }
    }

    fn start(&mut self, now: Now) -> Step<Copied> {
        self.now = now;
        self.exchange = match now {
            Now::Identifying => Exchange::read_rom(Speed::Regular),
            Now::Hurrying => Exchange::hurry(),
            _ => self.memory_command(now),
        };
        let step = self.exchange.begin();
        self.said(step)
    }

    // One chain of calls for all of them, because each one more is a hundred bytes of program.
    fn memory_command(&self, now: Now) -> Exchange {
        let is_eeprom = self.model == Model::Ds1971;
        let (address, length) = self.model.address(self.done);
        let address = &address[..length];
        let part = &self.memory[self.done..self.done + self.part()];
        let (command, about, data, count): (_, &[u8], &[u8], _) = match &now {
            Now::Handing => (WRITE_SCRATCH, address, part, 0),
            Now::Asking if is_eeprom => (READ_SCRATCH, address, &[], part.len()),
            Now::Asking => (READ_SCRATCH, &[], &[], 3 + part.len()),
            Now::Keeping((pattern, length)) => (COPY_SCRATCH, &pattern[..*length], &[], 0),
            Now::Identifying | Now::Hurrying | Now::Checking => (READ_MEMORY, address, &[], part.len()),
        };
        let pause = if matches!(now, Now::Keeping(_)) { self.patience() } else { 0 };
        Exchange::new(self.speed).to(None).send(&[command]).send(about).send(data).read(count).pause(pause)
    }

    fn check(&mut self) -> Step<Copied> {
        if self.done == self.memory.len() {
            return Step::Done(Copied::Whole);
        }
        self.start(Now::Checking)
    }

    /// Goes on at the speed that every wire can take, or gives up.
    fn trouble(&mut self, how: Copied) -> Step<Copied> {
        if self.speed == Speed::Regular {
            return Step::Done(how);
        }
        self.speed = Speed::Regular;
        self.tries = 0;
        self.check()
    }

    fn retry(&mut self) -> Step<Copied> {
        if self.tries == TRIES {
            return self.trouble(Copied::Refused);
        }
        self.tries += 1;
        self.start(Now::Handing)
    }

    fn said(&mut self, step: Step<<Exchange as Job>::Outcome>) -> Step<Copied> {
        let got = match step {
            Step::Do(op) => return Step::Do(op),
            Step::Done(Some(got)) => got,
            Step::Done(None) if matches!(self.now, Now::Identifying) => return Step::Done(Copied::Nothing),
            Step::Done(None) => return self.trouble(Copied::Part),
        };
        let part = &self.memory[self.done..self.done + self.part()];
        match self.now {
            Now::Identifying => {
                let rom = rom(&got);
                if !rom.is_right() {
                    return Step::Done(Copied::Nothing);
                }
                if rom != self.over {
                    return Step::Done(Copied::Other(rom));
                }
                if self.model.has_overdrive() { self.start(Now::Hurrying) } else { self.check() }
            }
            Now::Hurrying => {
                self.speed = Speed::Overdrive;
                self.check()
            }
            Now::Checking if got.starts_with(part) => {
                self.done += part.len();
                self.tries = 0;
                self.check()
            }
            Now::Checking => self.retry(),
            Now::Handing => self.start(Now::Asking),
            Now::Asking if self.model == Model::Ds1971 => {
                if got.starts_with(part) {
                    self.start(Now::Keeping(REALLY))
                } else {
                    self.retry()
                }
            }
            Now::Asking => {
                let [low, high, end, scratch @ ..] = got;
                let is_right = [low, high] == self.model.address(self.done).0 && scratch.starts_with(part);
                if is_right { self.start(Now::Keeping(([low, high, end], 3))) } else { self.retry() }
            }
            Now::Keeping(_) => self.start(Now::Checking),
        }
    }
}

impl Job for Copying<'_> {
    type Outcome = Copied;

    fn begin(&mut self) -> Step<Copied> {
        self.speed = Speed::Regular;
        if self.done == self.memory.len() {
            self.done = 0;
        }
        self.tries = 0;
        self.start(Now::Identifying)
    }

    fn go_on(&mut self, answer: Answer) -> Step<Copied> {
        let step = self.exchange.go_on(answer);
        self.said(step)
    }
}
