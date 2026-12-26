// SPDX-License-Identifier: GPL-3.0-only

//! The two halves of the engine for a host that does not have their code. On the device each half is a file of its own that
//! is loaded when its turn comes, so a host there only reaches them through a pointer. What each of these does is said at
//! the one of the same name in [`File`] and [`Script`].

use crate::door::{Function, Values};
use crate::fault::Fault;
use crate::language::Grammar;
use crate::library::Part;
use crate::reader::{File, Reading};
use crate::script::{CallId, Event, Place, Script};
use crate::value::Value;

/// A [`File`] that is being read.
pub trait FileDoor {
    fn read(&mut self, steps: u32) -> Reading;
    fn give(&mut self, bytes: &[u8]);
}

/// A [`Script`] that was taken up.
pub trait ScriptDoor {
    fn ready_to_read(&mut self) -> bool;
    fn start(&mut self) -> CallId;
    fn offer(&mut self, part: Part, is_there: bool);
    fn room_for_part(&mut self, size: usize) -> Result<Option<&mut [u8]>, Fault>;
    fn start_part(&mut self, part: Part);

    fn run(&mut self, steps: u32) -> Event;
    fn values(&mut self) -> Option<&mut dyn Values>;
    fn room_for(&mut self, bytes: usize, values: usize) -> Result<bool, Fault>;
    fn collect(&mut self);

    fn answer(&mut self, call: CallId, value: Value) -> bool;
    fn fail(&mut self, call: CallId, fault: Fault) -> bool;
    fn park(&mut self, call: CallId) -> bool;
    fn promise(&mut self, call: CallId) -> bool;
    fn settle(&mut self, call: CallId, result: Result<Value, Fault>) -> Result<bool, Fault>;
    fn end(&mut self, fault: Fault);
    fn call(&mut self, function: Function, this: Value, arguments: &[Value]) -> Result<CallId, Fault>;

    fn thrown(&self) -> Option<Value>;
    fn place(&self, index: usize) -> Option<Place<'_>>;
    fn subject(&self) -> &[u8];
}

impl<G: Grammar> FileDoor for File<'_, '_, G> {
    fn read(&mut self, steps: u32) -> Reading {
        self.read(steps)
    }

    fn give(&mut self, bytes: &[u8]) {
        self.give(bytes);
    }
}

impl ScriptDoor for Script<'_> {
    fn ready_to_read(&mut self) -> bool {
        self.ready_to_read()
    }

    fn start(&mut self) -> CallId {
        self.start()
    }

    fn offer(&mut self, part: Part, is_there: bool) {
        self.offer(part, is_there);
    }

    fn room_for_part(&mut self, size: usize) -> Result<Option<&mut [u8]>, Fault> {
        self.room_for_part(size)
    }

    fn start_part(&mut self, part: Part) {
        self.start_part(part);
    }

    fn run(&mut self, steps: u32) -> Event {
        self.run(steps)
    }

    fn values(&mut self) -> Option<&mut dyn Values> {
        match self.values() {
            Some(values) => Some(values),
            None => None,
        }
    }

    fn room_for(&mut self, bytes: usize, values: usize) -> Result<bool, Fault> {
        self.room_for(bytes, values)
    }

    fn collect(&mut self) {
        self.collect();
    }

    fn answer(&mut self, call: CallId, value: Value) -> bool {
        self.answer(call, value)
    }

    fn fail(&mut self, call: CallId, fault: Fault) -> bool {
        self.fail(call, fault)
    }

    fn park(&mut self, call: CallId) -> bool {
        self.park(call)
    }

    fn promise(&mut self, call: CallId) -> bool {
        self.promise(call)
    }

    fn settle(&mut self, call: CallId, result: Result<Value, Fault>) -> Result<bool, Fault> {
        self.settle(call, result)
    }

    fn end(&mut self, fault: Fault) {
        self.end(fault);
    }

    fn call(&mut self, function: Function, this: Value, arguments: &[Value]) -> Result<CallId, Fault> {
        self.call(function, this, arguments)
    }

    fn thrown(&self) -> Option<Value> {
        self.thrown()
    }

    fn place(&self, index: usize) -> Option<Place<'_>> {
        self.place(index)
    }

    fn subject(&self) -> &[u8] {
        self.subject()
    }
}
