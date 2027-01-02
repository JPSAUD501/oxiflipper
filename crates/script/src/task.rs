// SPDX-License-Identifier: GPL-3.0-only

//! How a step of a script that takes long is done in several turns.
//!
//! A step is made of tasks: find a field, make a block, copy a text. Most of them are over at once. One that is not does a
//! piece, writes down how far it came, and the step gives up. In the next turn the step begins again from its start. What
//! was done before is not done again: a task that is over only gives what it came to then.
//!
//! ```text
//! first turn   find the field: at 3   make the text: done   copy it: 1024 of 5000, gives up
//! next turn    at 3, says the list    done, says the list   copy it: 2048 of 5000, gives up
//! ```
//!
//! This holds because the script stands still in between, and because of two rules for whoever writes a step:
//!
//! - It comes to the same tasks in the same order each time. So it changes nothing that decides about them before the last
//!   one is over, or it [keeps](Task::keep) what it read.
//! - It takes nothing off the stack before that either.

use core::cell::Cell;
use core::ops::Range;

use crate::fault::Raised;
use crate::state::Words;
use crate::value::Value;

/// The most tasks of a step, and one more. An error that becomes a text has ten.
pub(crate) const MOST: usize = 12;

/// The work after which a step gives up, in the measure of [`Task::add_work`].
pub(crate) const TURN: u32 = 256;

#[repr(C)]
pub(crate) struct Task {
    done: Cell<usize>,
    /// How far the task came that is not over, and how far within that.
    at: Cell<usize>,
    inner: Cell<usize>,

    /// The task that the step comes to next.
    next: Cell<usize>,
    /// The work of this turn, and the most that it may be.
    work: Cell<u32>,
    most: Cell<u32>,
    /// Whether this turn did a piece. One that does none would never end the step.
    has_begun: Cell<bool>,
    /// Whether the step gave up because its turn is over.
    is_again: Cell<bool>,
    /// What the tasks came to that are over, and behind them what the one has made so far that is not.
    list: [Cell<Value>; MOST],
}

impl Task {
    pub fn new() -> Self {
        Self {
            list: [const { Cell::new(Value::EMPTY) }; MOST],
            done: Cell::new(0),
            at: Cell::new(0),
            inner: Cell::new(0),
            next: Cell::new(0),
            work: Cell::new(0),
            most: Cell::new(TURN),
            has_begun: Cell::new(false),
            is_again: Cell::new(false),
        }
    }

    pub fn carry(&mut self, words: &mut Words) {
        self.list.iter_mut().for_each(|value| words.value(value.get_mut()));
        words.size(self.done.get_mut());
        words.size(self.at.get_mut());
        words.size(self.inner.get_mut());
    }

    /// A turn of a step begins, with the first of its tasks.
    #[inline(always)]
    pub fn begin(&self) {
        self.begin_with(TURN);
    }

    /// Something begins for the host, which is done in one go.
    pub fn begin_whole(&self) {
        self.begin_with(u32::MAX);
    }

    /// Whether what goes on is that, and cannot wait for anything.
    pub fn is_whole(&self) -> bool {
        self.most.get() == u32::MAX
    }

    #[inline(always)]
    fn begin_with(&self, most: u32) {
        self.next.set(0);
        self.work.set(0);
        self.most.set(most);
        self.has_begun.set(false);
        self.is_again.set(false);
    }

    /// The step is over.
    #[inline(always)]
    pub fn end(&self) {
        self.done.set(0);
        self.at.set(0);
        self.inner.set(0);
        self.list[0].set(Value::EMPTY);
    }

    /// Whether no step is in the middle.
    pub fn is_at_rest(&self) -> bool {
        self.done.get() == 0 && self.at.get() == 0 && self.inner.get() == 0 && self.list[0].get() == Value::EMPTY
    }

    pub fn is_again(&self) -> bool {
        self.is_again.get()
    }

    /// What one of the tasks made or found, or is at.
    pub fn value(&self, index: usize) -> Value {
        self.list.get(index).filter(|_| index <= self.done.get()).map_or(Value::EMPTY, Cell::get)
    }

    pub fn work(&self) -> u32 {
        self.work.get()
    }

    /// Counts what a step does for longer than most steps take. One is a word that is looked at, a field that is compared,
    /// or some bytes that are read: up to about 75 instructions of the chip.
    pub fn add_work(&self, work: usize) {
        self.work.set(self.work.get() + work as u32);
    }

    /// What the next task came to, if it is over.
    pub fn finished(&self) -> Option<Value> {
        let next = self.next.get();
        if next >= self.done.get() {
            return None;
        }
        self.next.set(next + 1);
        self.list.get(next).map(Cell::get)
    }

    /// The task is over, and came to this.
    pub fn finish(&self, value: Value) {
        self.start(value);
        let done = self.done.get() + 1;
        debug_assert!(done < MOST, "a step has more tasks than there is room for");
        self.done.set(done);
        self.next.set(done);
        self.at.set(0);
        self.start(Value::EMPTY);
    }

    /// What the task has made so far.
    pub fn started(&self) -> Value {
        self.list.get(self.done.get()).map_or(Value::EMPTY, Cell::get)
    }

    pub fn start(&self, value: Value) {
        if let Some(place) = self.list.get(self.done.get()) {
            place.set(value);
        }
    }

    /// Does a task that comes to one value.
    pub fn once(&self, act: impl FnOnce() -> Result<Value, Raised>) -> Result<Value, Raised> {
        if let Some(value) = self.finished() {
            return Ok(value);
        }
        let value = act()?;
        self.finish(value);
        Ok(value)
    }

    /// Holds a value that the step reads before it changes it.
    pub fn keep(&self, value: Value) -> Value {
        self.once(|| Ok(value)).unwrap_or(value)
    }

    /// The task goes on with the next one of several things, from its start.
    pub fn go_on_with(&self, value: Value) -> Result<(), Raised> {
        self.start(value);
        self.at.set(0);
        if self.is_over() { Err(self.give_up()) } else { Ok(()) }
    }

    /// How far the task came.
    pub fn at(&self) -> usize {
        self.at.get()
    }

    /// The task comes to this place. If the turn is over, it goes on here in the next one.
    pub fn go_to(&self, at: usize) -> Result<(), Raised> {
        // Coming back to where the last turn ended gets it nowhere yet.
        if at != self.at.replace(at) && self.is_over() { Err(self.give_up()) } else { Ok(()) }
    }

    fn go_on(&self) -> Result<(), Raised> {
        if self.has_begun.replace(true) && self.is_over() { Err(self.give_up()) } else { Ok(()) }
    }

    /// Whether the turn has done as much as it may.
    pub fn is_over(&self) -> bool {
        self.work.get() >= self.most.get()
    }

    /// The step made something that it needed first, and begins again as if it had always been there. It changed nothing
    /// else yet. What is done in one go only goes on.
    pub fn start_over(&self) -> Result<(), Raised> {
        if self.is_whole() {
            return Ok(());
        }
        self.end();
        Err(self.give_up())
    }

    fn give_up(&self) -> Raised {
        self.is_again.set(true);
        Raised
    }

    /// The next piece of a task that goes through so many things, and nothing once it is through. Then it is over, and came
    /// to what it had [started](Self::start) with.
    pub fn piece(&self, all: usize, most: usize) -> Result<Option<Range<usize>>, Raised> {
        if self.finished().is_some() {
            return Ok(None);
        }
        let at = self.at.get();
        if at >= all {
            self.finish(self.started());
            return Ok(None);
        }
        self.go_on()?;
        let end = (at + most).min(all);
        self.at.set(end);
        Ok(Some(at..end))
    }

    /// The same within one thing that a task goes through, and as often as that has things that are long.
    pub fn inner_piece(&self, all: usize, most: usize) -> Result<Option<Range<usize>>, Raised> {
        let at = self.inner.get();
        if at >= all {
            self.inner.set(0);
            return Ok(None);
        }
        self.go_on()?;
        let end = (at + most).min(all);
        self.inner.set(end);
        Ok(Some(at..end))
    }

    /// Leaves such a thing before its end.
    pub fn end_inner(&self) {
        self.inner.set(0);
    }
}
