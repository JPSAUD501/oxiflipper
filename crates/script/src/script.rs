// SPDX-License-Identifier: GPL-3.0-only

use crate::code::FILE_NAME;
use crate::door::{ClassId, Classes, Function, Values};
use crate::fault::Fault;
use crate::machine::{Machine, SMALL, Stop};
use crate::memory::{FEWEST_FREE, Memory, Root, WORD};
use crate::reader::Wrong;
use crate::value::{Spot, Value};

/// The number of a call: of a function of the host by the script, or of something that the host started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CallId(u32);

/// What [`Script::run`] came to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    /// The steps are used up, and the script goes on with the next run. At rest, the host can work with its
    /// [values](Script::values) before that.
    Paused { at_rest: bool },
    /// The script calls a function of the host, which is the one at that place in the class. It waits for
    /// [`Script::answer`] or [`Script::fail`].
    Call(CallId, ClassId, u8),
    /// The file, or the function that the host called, is done.
    Returned(CallId, Value),
    /// No script reaches an object of the host any more: its class, and its number there.
    Dropped(ClassId, u32),
    /// The script is over. [`Script::place`] and [`Script::subject`] say where and what.
    Failed(Fault),
    /// There is nothing to run until the host answers, or calls a function.
    Idle,
}

/// Where a call stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place<'s> {
    pub file: &'s [u8],
    pub line: u32,
}

/// A script and everything that it made, in one block of memory. To stop it, the host lets go of it, and of the objects
/// that it did not hear of in an [`Event::Dropped`] yet.
///
/// All that is outside of the block is written into it by [`Self::pause`]. Then the script is the block and nothing else,
/// and goes on from there with [`Self::resume`], also at another address. It is how a [`File`](crate::File) gets in, too.
pub struct Script<'m> {
    machine: Machine<'m>,
    /// What was wrong with the last file.
    wrong: Option<Wrong>,
}

impl<'m> Script<'m> {
    /// A script takes up to 256 KB. With less than 1.5 KB it does not get far.
    pub fn new(block: &'m mut [u8], classes: &'m Classes) -> Result<Self, Fault> {
        let mut machine = Machine::new(Memory::new(block)?, classes);
        let global = machine.attempt(|machine| machine.new_object(Value::NULL))?;
        machine.memory.set_root(Root::Global, global);
        Ok(Self { machine, wrong: None })
    }

    /// Goes on with the script that was put down in a block, if there is one. The classes are the ones that it had, in the
    /// same order.
    pub fn resume(block: &'m mut [u8], classes: &'m Classes) -> Option<Self> {
        let mut machine = Machine::new(Memory::take_up(block)?, classes);
        machine.carry(false);
        let mut wrong = Wrong::default();
        wrong.carry(&mut machine.memory.wrong(false));
        Some(Self { machine, wrong: wrong.fault.is_some().then_some(wrong) })
    }

    /// Puts the script down, wherever it is. The block has to come back as it is now.
    pub fn pause(mut self) -> &'m mut [u8] {
        self.machine.carry(true);
        self.machine.memory.put_down()
    }

    // Files.

    /// Whether a [`File`](crate::File) can be read now: no code of the script runs, and what it does not reach any more was
    /// thrown away, because the reader cannot do that. If it is not so, a [run](Self::run) gets nearer to it.
    pub fn ready_to_read(&mut self) -> bool {
        self.machine.is_still() && self.is_tidy()
    }

    /// Runs the file that was read last, before anything else that waits. If something was wrong with it, that is the next
    /// event.
    pub fn start(&mut self) -> CallId {
        self.machine.fault = match &self.wrong {
            Some(wrong) => wrong.fault,
            None if self.machine.memory.root(Root::File).as_spot().is_none() => Some(Fault::Changed),
            None => self.machine.fault,
        };
        CallId(self.machine.start_file())
    }

    // Running.

    /// Runs the script for about so many steps, and comes back, whatever the script is.
    ///
    /// A step takes up to a thousand instructions of the chip. What takes longer, such as joining two long texts, counts for
    /// as many steps as that is, and is cut in parts. So is looking for memory. A run goes past its end by one such part at
    /// most, and a run of one step takes no more than 100,000 instructions, which is 2 ms at 64 MHz if each takes 1.3
    /// cycles.
    pub fn run(&mut self, steps: u32) -> Event {
        if let Some((class, handle)) = self.machine.next_dropped() {
            return Event::Dropped(class, handle);
        }
        let result = match self.machine.fault.take().filter(|_| !self.machine.is_over) {
            Some(fault) => Err(fault),
            None => self.machine.run(steps),
        };
        match result {
            Ok(Stop::Paused) => Event::Paused { at_rest: self.machine.is_at_rest() },
            Ok(Stop::Call(id, class, item)) => Event::Call(CallId(id), ClassId(class), item),
            Ok(Stop::Returned(id, value)) => Event::Returned(CallId(id), value),
            Ok(Stop::Idle) => Event::Idle,
            Err(fault) => {
                // What the last step was at is given up.
                self.machine.memory.task.end();
                self.machine.is_over = true;
                Event::Failed(fault)
            }
        }
    }

    /// The values of the script, if it is at rest. It is with every event but some of [`Event::Paused`].
    pub fn values(&mut self) -> Option<&mut (dyn Values + 'm)> {
        if self.machine.is_at_rest() { Some(&mut self.machine) } else { None }
    }

    /// Whether so many bytes in so many values can be made, and before that a few small ones. If not, the script looks for
    /// them with the next [runs](Self::run), up to one that comes back at rest. Then the host asks again. It is an error if
    /// they are not there for as long as the script uses what it has.
    ///
    /// A list or an object that grows moves to a new place when it has to, so it needs twice the bytes that it has then.
    pub fn room_for(&mut self, bytes: usize, values: usize) -> Result<bool, Fault> {
        if !self.machine.is_at_rest() {
            return Ok(false);
        }
        let memory = &mut self.machine.memory;
        let (words, places) = (bytes.div_ceil(WORD) + values + SMALL, values + FEWEST_FREE);
        if memory.room() >= words && memory.spares >= places {
            return Ok(true);
        }
        if memory.is_clean && memory.collection.was_for(words, places) {
            return Err(Fault::Memory);
        }
        memory.start_collection(words, places, true);
        Ok(false)
    }

    /// Finds everything that the script does not reach any more, with the next runs. The machine does it when memory runs
    /// out, and a host that waits for an [`Event::Dropped`] can have it earlier. It does nothing while the script is not at
    /// rest.
    pub fn collect(&mut self) {
        self.is_tidy();
    }

    fn is_tidy(&mut self) -> bool {
        let is_at_rest = self.machine.is_at_rest();
        if is_at_rest && !self.machine.memory.is_clean {
            self.machine.memory.start_collection(0, 0, true);
            return false;
        }
        is_at_rest
    }

    /// Gives the script what a function that it called came to, now or any time later. It says whether that call waits.
    pub fn answer(&mut self, call: CallId, value: impl Into<Value>) -> bool {
        self.machine.answer(call.0, value.into())
    }

    /// Ends the script, because of a function that it called or of anything else.
    pub fn fail(&mut self, fault: Fault) {
        self.machine.fault = Some(fault);
    }

    /// Calls a function of the script. It runs when the ones before it returned and the script waits for the host or has
    /// nothing to do, up to its [`Event::Returned`]. The script has to be at rest.
    pub fn call(&mut self, function: Function, this: Value, arguments: &[Value]) -> Result<CallId, Fault> {
        if !self.machine.is_at_rest() {
            return Err(Fault::Busy);
        }
        self.machine.attempt(|machine| machine.call_later(function.into(), this, arguments)).map(CallId)
    }

    /// What the last run did, for a test of how long one can take.
    #[cfg(test)]
    pub(crate) fn work(&self) -> u32 {
        self.machine.memory.work()
    }

    // Errors.

    /// Where the script stands: the line that runs, the one that called its function, and so on.
    pub fn place(&self, index: usize) -> Option<Place<'_>> {
        let file = |unit| match self.machine.memory.next_unit(unit) {
            Some(there) if there == unit => {
                self.machine.text(Value::text(Spot { unit, at: FILE_NAME })).unwrap_or_default()
            }
            // There was no room for as much as its name.
            _ => &[],
        };
        let before = match &self.wrong {
            Some(wrong) if index == 0 => return Some(Place { file: file(wrong.unit), line: wrong.line }),
            wrong => wrong.is_some() as usize,
        };
        let spot = self.machine.place(index - before)?;
        Some(Place { file: file(spot.unit), line: self.machine.line(spot) })
    }

    /// What a [`Fault`] is about.
    pub fn subject(&self) -> &[u8] {
        match &self.wrong {
            Some(wrong) => wrong.near(),
            None => self.machine.text(self.machine.memory.root(Root::Subject)).unwrap_or_default(),
        }
    }
}
