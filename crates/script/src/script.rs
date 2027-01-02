// SPDX-License-Identifier: GPL-3.0-only

use crate::code::FILE_NAME;
use crate::device::Code;
use crate::door::{ClassId, Classes, Function, Values};
use crate::fault::Fault;
use crate::library::Part;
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
    /// [`Script::answer`] or [`Script::fail`]. With [`Script::park`] the host can call functions of the script meanwhile.
    Call(CallId, ClassId, u8),
    /// The file, or the function that the host called, is done. What it left to be done later goes on with the next runs, up
    /// to [`Event::Idle`]. An `async` function comes to a promise at once, and a file that waits at its top to its end.
    Returned(CallId, Value),
    /// An error went past this call to whoever catches it. If the script waited for the host, it waits no more. If the
    /// host started it, it does not return.
    Left(CallId),
    /// No script reaches an object of the host any more: its class, and its number there.
    Dropped(ClassId, u32),
    /// The script uses a method of this part of the library. The host puts its code into the [place](Script::room_for_part)
    /// for it and [starts](Script::start_part) it, or [says](Script::offer) that it has none.
    Needs(Part),
    /// The script uses code for the chip that is a file of its own. The host loads it, [gives](Classes::bring) it to the
    /// classes for as long as the script lives, and runs on. Without it the host [ends](Script::end) the script.
    NeedsCode(Code),
    /// There is no memory for what the script does next. The host gives it [a larger block](crate::resize) and runs on, or
    /// [ends](Script::end) it with [`Fault::Memory`].
    NeedsRoom,
    /// The script is over. [`Script::place`] and [`Script::subject`] say where and what.
    Failed(Fault),
    /// There is nothing to run until the host answers, or calls a function. If the script waits for neither an answer nor a
    /// [promise](Script::promise), and nobody is going to call it, that is its end.
    Idle,
}

/// Where a call stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place<'s> {
    pub file: &'s [u8],
    pub line: u32,
}

/// Makes a block the memory of a new script that was put down, for the reader of its first [`File`](crate::File) or for
/// [`Script::resume`]. A script takes up to 256 KB. With less than 1.5 KB it does not get far.
pub fn prepare(block: &mut [u8]) -> Result<(), Fault> {
    Memory::new(block)?.put_down();
    Ok(())
}

/// A script and everything that it made, in one block of memory. To stop it, the host lets go of it, and of the objects
/// that it did not hear of in an [`Event::Dropped`] yet.
///
/// All that is outside of the block is written into it by [`Self::pause`]. Then the script is the block and nothing else,
/// and goes on from there with [`Self::resume`], also at another address. It is how a [`File`](crate::File) gets in, too.
pub struct Script<'m> {
    machine: Machine<'m>,
}

impl<'m> Script<'m> {
    /// A new one, in a block that was [prepared](prepare) for it here.
    pub fn new(block: &'m mut [u8], classes: &'m Classes) -> Result<Self, Fault> {
        prepare(block)?;
        Self::resume(block, classes).ok_or(Fault::Memory)
    }

    /// Goes on with the script that was put down in a block, if there is one. The classes are the ones that it had, in the
    /// same order.
    pub fn resume(block: &'m mut [u8], classes: &'m Classes) -> Option<Self> {
        let mut machine = Machine::new(Memory::take_up(block)?, classes);
        machine.carry(false);
        Some(Self { machine })
    }

    /// Puts the script down, wherever it is. The block has to come back as it is now.
    pub fn pause(mut self) -> &'m mut [u8] {
        self.machine.carry(true);
        self.machine.memory.put_down()
    }

    // Files.

    /// Whether a [`File`](crate::File) can be read now: no code of the script runs, and what it does not reach any more was
    /// thrown away, because the reader cannot do that. If it is not so, a [run](Self::run) gets nearer to it. With
    /// [`Event::NeedsCode`] it says the same about [another size](crate::resize) of the block.
    pub fn ready_to_read(&mut self) -> bool {
        (self.machine.needs_code.is_some() || self.machine.is_still()) && self.is_tidy()
    }

    /// Whether there is a file for a part of the library. A new script has none, and then its methods are not there.
    pub fn offer(&mut self, part: Part, is_there: bool) {
        self.machine.offer(part, is_there);
    }

    /// The place for a part that the script [needs](Event::Needs), whose [code](crate::compile) has so many bytes. If there
    /// is none, a [run](Self::run) gets nearer to it, as for [`Self::room_for`].
    ///
    /// What is written there has to be that code, byte for byte, of this version of the engine.
    pub fn room_for_part(&mut self, size: usize) -> Result<Option<&mut [u8]>, Fault> {
        if !self.room_for(size, 1)? {
            return Ok(None);
        }
        self.machine.place_part(size).map(Some)
    }

    /// Goes on with a script that needs this part, whose code is in the place for it.
    pub fn start_part(&mut self, part: Part) {
        self.machine.start_part(part);
    }

    /// Runs the file that was read last, before anything else that waits. If something was wrong with it, that is an error
    /// where the script waits for the file.
    pub fn start(&mut self) -> CallId {
        let id = self.machine.start_file();
        let wrong = match Wrong::read(&self.machine.memory) {
            Some(wrong) => wrong.fault,
            None if self.machine.memory.root(Root::File).as_spot().is_none() => Some(Fault::Changed),
            None => None,
        };
        if let Some(fault) = wrong {
            self.machine.start_throw(fault);
        }
        CallId(id)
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
            Some(fault) => {
                self.machine.forget_error();
                Err(fault)
            }
            None => self.machine.run(steps),
        };
        match result {
            Ok(Stop::Paused) => Event::Paused { at_rest: self.machine.is_at_rest() },
            Ok(Stop::Call(id, class, item)) => Event::Call(CallId(id), ClassId(class), item),
            Ok(Stop::Returned(id, value)) => Event::Returned(CallId(id), value),
            Ok(Stop::Left(id)) => Event::Left(CallId(id)),
            Ok(Stop::Needs(part)) => Event::Needs(part),
            Ok(Stop::NeedsCode(code)) => Event::NeedsCode(code),
            Ok(Stop::NeedsRoom) => Event::NeedsRoom,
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

    // The three ways in which a function of the host answers. It is done at once or in a while, and the script stands still
    // up to then. It is done in a while, and the script can be called meanwhile. Or it gives the script a promise at once,
    // and the script goes on.

    /// Gives the script what a function that it called came to, now or any time later. It says whether that call waits.
    pub fn answer(&mut self, call: CallId, value: impl Into<Value>) -> bool {
        self.machine.answer(call.0, value.into())
    }

    /// The function that the script called fails with an error, which the script can catch there. What it is about, the host
    /// [says](Values::blame) before. It says whether that call waits.
    pub fn fail(&mut self, call: CallId, fault: Fault) -> bool {
        self.machine.fail(call.0, fault)
    }

    /// The function that the script called gives it a promise, which the host [settles](Self::settle) later. It says whether
    /// that call waits.
    pub fn promise(&mut self, call: CallId) -> bool {
        self.machine.promise(call.0)
    }

    /// How something ended that the script waits for: one of the two, or the promise that it was given. For a promise the
    /// script has to be at rest and to have room, as for [`Self::call`]. It says whether the call or the promise is there;
    /// a promise that nobody holds any more is.
    pub fn settle(&mut self, call: CallId, result: Result<Value, Fault>) -> Result<bool, Fault> {
        let is_answered = match result {
            Ok(value) => self.answer(call, value),
            Err(fault) => self.fail(call, fault),
        };
        if is_answered || self.machine.memory.part(Part::Promises).as_spot().is_none() {
            return Ok(is_answered);
        }
        if !self.machine.is_at_rest() {
            return Err(Fault::Busy);
        }
        self.machine.attempt(|machine| machine.settle_later(call.0, result)).map(|()| true)
    }

    /// The script can be [called](Self::call) while it waits for this answer, as in the loop that brings it its events. It
    /// says whether that call waits.
    pub fn park(&mut self, call: CallId) -> bool {
        self.machine.park(call.0)
    }

    /// Ends the script with the next run. It cannot catch this.
    pub fn end(&mut self, fault: Fault) {
        self.machine.fault = Some(fault);
    }

    /// Calls a function of the script, which comes to its [`Event::Returned`] or [`Event::Left`]. It begins when the ones
    /// before it are done, and the script has nothing to do or is [parked](Self::park). The script has to be at rest.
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

    /// What the script threw, if it is over because nobody caught that.
    pub fn thrown(&self) -> Option<Value> {
        let is_thrown = self.machine.is_over && self.machine.thrown == Some(Fault::Thrown);
        is_thrown.then(|| self.machine.memory.root(Root::Thrown))
    }

    /// Where the script stands: the line that runs, the one that called its function, and so on. When it ended with an
    /// error, that is where the error was made, for the last eight calls if it was caught on its way.
    pub fn place(&self, index: usize) -> Option<Place<'_>> {
        let (unit, line) = match self.machine.memory.root(Root::Trace).as_block() {
            Some(trace) if self.machine.is_over => self.machine.place_in(trace, index)?,
            _ => match Wrong::read(&self.machine.memory) {
                Some(wrong) if index == 0 => (wrong.unit, wrong.line),
                wrong => {
                    let spot = self.machine.place(index - wrong.is_some() as usize)?;
                    (spot.unit, self.machine.line(spot))
                }
            },
        };
        // Without the room for a file there is not even its name.
        let is_there = self.machine.memory.is_unit(unit);
        let file = is_there.then(|| self.machine.text(Value::text(Spot { unit, at: FILE_NAME }))).flatten();
        Some(Place { file: file.unwrap_or_default(), line })
    }

    /// What a [`Fault`] is about.
    pub fn subject(&self) -> &[u8] {
        match Wrong::read(&self.machine.memory) {
            Some(wrong) => wrong.near_in(&self.machine.memory),
            None => self.machine.text(self.machine.memory.root(Root::Subject)).unwrap_or_default(),
        }
    }
}
