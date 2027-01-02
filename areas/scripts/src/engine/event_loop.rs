// SPDX-License-Identifier: GPL-3.0-only

//! The module `event_loop`: who listens to what, the timers and the queues of a script, and whose turn it is.
//!
//! What happens somewhere else comes in here with [`EventLoop::push`], also while the code of this is not there. So a script
//! that only asks another module for something has no need of it.

use oxiflipper_design::Line;
use oxiflipper_script::{Choice, ClassId, Fault, Function, Kept, List, OneOf, ScriptDoor, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Job, ROOM, State, Which};
use super::host;
use super::life::{How, Idle, Reply, Source, Wait, What};
use super::table::Table;
use super::things::things;

#[derive(Clone, Copy)]
enum Call {
    Subscribe,
    Run,
    Stop,
    Timer,
    Queue,
    Send,
    Cancel,
}

things! {
    Call, Which::EventLoop.first();
    EventLoop {
        "subscribe": Call::Subscribe,
        "run": Call::Run,
        "stop": Call::Stop,
        "timer": Call::Timer,
        "queue": Call::Queue,
    }
    Subscription { "cancel": Call::Cancel, }
    Queue { "send": Call::Send, }
}

/// How often a timer fires.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Often {
    Once,
    Again,
}

impl Choice for Often {
    const CHOICES: &'static [(&'static str, Self)] = &[("oneshot", Self::Once), ("periodic", Self::Again)];
}

/// What happened and the script did not hear of yet, the oldest first.
#[derive(Default)]
struct Happened {
    all: Table<(Source, What), { Self::MOST }>,
    count: usize,
}

impl Happened {
    const MOST: usize = 32;

    const fn is_repeat(what: What) -> bool {
        matches!(what, What::Input { how: How::Repeat, .. } | What::Key { how: How::Repeat, .. })
    }

    /// When there are too many, a key that is still down is the first to go. Says whether there was room.
    fn push(&mut self, source: Source, what: What) -> bool {
        if self.count == Self::MOST {
            let repeat = self.all.iter().position(|one| one.is_some_and(|one| Self::is_repeat(one.1)));
            let Some(repeat) = repeat.filter(|_| !Self::is_repeat(what)) else { return false };
            self.all[repeat..].rotate_left(1);
            self.count -= 1;
        }
        self.all[self.count] = Some((source, what));
        self.count += 1;
        true
    }

    fn pop(&mut self) -> Option<(Source, What)> {
        let first = self.all[0].take()?;
        self.all.rotate_left(1);
        self.count -= 1;
        Some(first)
    }
}

struct Timer {
    every: Option<u32>,
    next: Option<u64>,
}

struct Queue {
    /// A list, of which the first ones were heard already.
    messages: Kept,
    heard: usize,
    most: usize,
}

struct Subscription {
    /// Another one for each, however many there are at a time.
    number: u32,
    source: Source,
    /// What the script calls the source, which is there for as long as somebody listens to it.
    kept: Kept,
    itself: Kept,
    callback: Kept,
    /// What the function gets besides, which it can change.
    more: Kept,
}

/// Something that happened, on its way to everybody who listens.
struct Firing {
    source: Source,
    item: Kept,
    /// The place of the next one who may listen, and only those who did before it happened.
    next: usize,
    before: u32,
}

/// The most values that a function can get besides the two that every one gets.
const MORE: usize = 16;

/// The queues come after the timers, among the sources of this.
const TIMERS: usize = 16;

#[derive(Default)]
pub struct EventLoop {
    /// How many subscriptions there were.
    subscribed: u32,
    is_stopped: bool,
    /// Whose turn it is when both have something.
    was_timer: bool,
    firing: Option<Firing>,
    timers: Table<Timer, TIMERS>,
    queues: Table<Queue, 8>,
    subscriptions: Table<Subscription, 32>,
    happened: Happened,
}

impl State for EventLoop {}

// What is always there.
impl EventLoop {
    pub fn is_listening(&self, source: Source) -> bool {
        self.subscriptions.iter().flatten().any(|one| one.source == source)
    }

    /// Whether there is no room for more.
    pub const fn is_full(&self) -> bool {
        self.happened.count == Happened::MOST
    }

    /// Something happened. Says whether there was room for it.
    pub fn push(&mut self, source: Source, what: What) -> bool {
        self.happened.push(source, what)
    }

    /// A list that the function gives back is what it gets the next time.
    pub fn returned(&mut self, values: &mut dyn Values, number: u32, value: Value) -> Result<(), Fault> {
        let Some(new) = values.read_as::<List>(value) else { return Ok(()) };
        // It may have cancelled itself.
        let Some(one) = self.subscriptions.iter_mut().flatten().find(|one| one.number == number) else { return Ok(()) };
        let old: Option<List> = read(values, &one.more);
        if old.is_none_or(|old| values.length(old) != values.length(new)) {
            return Err(Fault::BadArgument(1));
        }
        let new = values.keep(value)?;
        values.release(core::mem::replace(&mut one.more, new));
        Ok(())
    }

    /// No script reaches this source or this screen any more.
    pub fn gone(&mut self, values: &mut dyn Values, class: ClassId, number: u32) {
        if class == super::views::VIEW {
            let source = Source::view(number as u8);
            return self.cancel(values, &|one| one.source == source);
        }
        let Source { of: Which::EventLoop, at } = Source::of(number) else { return };
        if class != host::Thing::Source.id() {
            return;
        }
        let at = usize::from(at);
        if let Some(timer) = self.timers.get_mut(at) {
            *timer = None;
        } else if let Some(queue) = self.queues.get_mut(at - TIMERS).and_then(Option::take) {
            values.release(queue.messages);
        }
    }

    /// Nobody hears any more what this is true of.
    fn cancel(&mut self, values: &mut dyn Values, is_it: &dyn Fn(&Subscription) -> bool) {
        for place in self.subscriptions.iter_mut() {
            if let Some(gone) = place.take_if(|one| is_it(one)) {
                for kept in [gone.kept, gone.itself, gone.callback, gone.more] {
                    values.release(kept);
                }
            }
        }
    }
}

const fn timer(at: u8) -> Source {
    Source { of: Which::EventLoop, at }
}

const fn queue(at: u8) -> Source {
    Source { of: Which::EventLoop, at: TIMERS as u8 + at }
}

fn read<T: oxiflipper_script::Argument>(values: &dyn Values, kept: &Kept) -> Option<T> {
    values.read_as(values.kept(kept))
}

impl Queue {
    /// The messages, and how many of them there are altogether.
    fn all(&self, values: &dyn Values) -> Option<(List, usize)> {
        let all = read::<List>(values, &self.messages)?;
        Some((all, values.length(all)))
    }

    /// How many nobody heard yet.
    fn waiting(&self, values: &dyn Values) -> usize {
        self.all(values).map_or(0, |(_, count)| count.saturating_sub(self.heard))
    }

    /// Another list, without what was heard.
    fn shorten(&mut self, values: &mut dyn Values) -> Result<(), Fault> {
        let Some((old, count)) = self.all(values) else { return Ok(()) };
        let new = values.new_list()?;
        for place in self.heard..count {
            values.append(new, values.element(old, place))?;
        }
        let new = values.keep(new.into())?;
        values.release(core::mem::replace(&mut self.messages, new));
        self.heard = 0;
        Ok(())
    }
}

impl EventLoop {
    fn subscribe(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let kept: Value = values.argument(0)?;
        let source = values.handle(kept, host::Thing::Source.id()).ok_or(Fault::BadArgument(0))?;
        let callback: Function = values.argument(1)?;
        let more = values.new_list()?;
        let mut count = 0;
        while let Some(value) = values.given(2 + count) {
            if count == MORE {
                return Err(Fault::TooLarge);
            }
            values.append(more, value)?;
            count += 1;
        }
        let number = self.subscribed;
        // A number has 25 bits there, and nobody subscribes as often as that.
        let itself = values.new_handle(Thing::Subscription.id(), number)?;
        let (_, place) = self.subscriptions.room()?;
        *place = Some(Subscription {
            number,
            source: Source::of(source),
            kept: values.keep(kept)?,
            itself: values.keep(itself.into())?,
            callback: values.keep(callback.into())?,
            more: values.keep(more.into())?,
        });
        self.subscribed += 1;
        Ok(itself.into())
    }

    fn happens(&mut self, values: &mut dyn Values, source: Source, item: Value) -> Result<(), Fault> {
        let item = values.keep(item)?;
        self.firing = Some(Firing { source, item, next: 0, before: self.subscribed });
        Ok(())
    }

    /// Everybody heard it.
    fn fired(&mut self, values: &mut dyn Values) {
        if let Some(firing) = self.firing.take() {
            values.release(firing.item);
        }
    }

    /// Calls the next function that listens to what happened.
    fn fire(&mut self, script: &mut dyn ScriptDoor) -> Result<Option<Idle>, Fault> {
        let Some(firing) = &mut self.firing else { return Ok(None) };
        let values = script.values().ok_or(Fault::Busy)?;
        while let Some(one) = self.subscriptions.get(firing.next) {
            firing.next += 1;
            let Some(one) = one.as_ref().filter(|one| one.source == firing.source && one.number < firing.before) else {
                continue;
            };
            let mut given = [Value::UNDEFINED; 2 + MORE];
            (given[0], given[1]) = (values.kept(&one.itself), values.kept(&firing.item));
            let mut count = 2;
            if let Some(more) = read::<List>(values, &one.more) {
                let all = values.length(more).min(MORE);
                (0..all).for_each(|at| given[2 + at] = values.element(more, at));
                count += all;
            }
            let Some(callback) = read::<Function>(values, &one.callback) else { continue };
            let number = one.number;
            let id = script.call(callback, Value::UNDEFINED, &given[..count])?;
            return Ok(Some(Idle::Called(id, number)));
        }
        self.fired(values);
        Ok(None)
    }

    /// The next message of a queue, if one has any. There may have to be room before it is heard.
    fn hear_queue(&mut self, script: &mut dyn ScriptDoor) -> Result<Option<Idle>, Fault> {
        for at in 0..self.queues.len() {
            let Some(one) = &mut self.queues[at] else { continue };
            let values = script.values().ok_or(Fault::Busy)?;
            let Some((all, count)) = one.all(values).filter(|(_, count)| one.heard < *count) else { continue };
            let message = values.element(all, one.heard);
            // The list only grows, so another one takes its place from time to time.
            if one.heard + 1 >= 2 * one.most.max(8) {
                if !script.room_for(ROOM.0 + 16 * (count - one.heard), ROOM.1)? {
                    return Ok(Some(Idle::Looks));
                }
                one.heard += 1;
                one.shorten(script.values().ok_or(Fault::Busy)?)?;
            } else {
                one.heard += 1;
            }
            self.happens(script.values().ok_or(Fault::Busy)?, queue(at as u8), message)?;
            return Ok(Some(Idle::Again));
        }
        Ok(None)
    }
}

/// What a script gets for something that happened.
fn item(values: &mut dyn Values, what: What, typed: &str) -> Result<Value, Fault> {
    let (names, [one, other]) = match what {
        What::Nothing => return Ok(Value::UNDEFINED),
        What::Truth(is_so) => return Ok(Value::bool(is_so)),
        What::Number(number) => return values.new_number(number),
        What::Word(word) => return values.new_text(word.as_bytes()),
        What::Typed => return values.new_text(typed.as_bytes()),
        What::TypedBytes => {
            let mut bytes = [0; crate::work::BYTES];
            let count = (typed.len() / 2).min(bytes.len());
            let digit = |letter: u8| (letter as char).to_digit(16).unwrap_or(0) as u8;
            for (byte, &[high, low]) in bytes.iter_mut().zip(typed.as_bytes().as_chunks().0) {
                *byte = digit(high) << 4 | digit(low);
            }
            return values.new_buffer(&bytes[..count]);
        }
        What::Input { index, how } => {
            (["index", "type"], [values.new_number(index.into())?, values.new_text(how.name())?])
        }
        What::Key { key, how } => (["key", "type"], [values.new_text(key.as_bytes())?, values.new_text(how.name())?]),
        What::Value { item, value } => {
            (["itemIndex", "valueIndex"], [values.new_number(item.into())?, values.new_number(value.into())?])
        }
    };
    let object = values.new_object()?;
    values.set(object, names[0], one)?;
    values.set(object, names[1], other)?;
    Ok(object.into())
}

impl Device for EventLoop {
    fn module(&mut self, _: &str, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::EventLoop.id().into())
    }

    fn room(&self, values: &dyn Values, called: &Called<'_>) -> (usize, usize) {
        let sends = values.this(Thing::Queue.id()).ok().filter(|_| called.class == Thing::Queue as u8);
        let queue = sends.and_then(|at| self.queues.get(at as usize)?.as_ref());
        queue.and_then(|queue| queue.all(values)).map_or(ROOM, |(_, count)| (8 * count, 1))
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: &Called<'_>,
        _: &mut Option<Job>,
        _: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        let value = match called.does(find)? {
            Call::Subscribe => self.subscribe(values)?,
            Call::Run => return Ok(Reply::Waits(Wait::Loop)),
            Call::Stop => {
                self.is_stopped = true;
                Value::UNDEFINED
            }
            Call::Timer => {
                let OneOf(often): OneOf<Often> = values.argument(0)?;
                let time: u32 = values.argument(1)?;
                let every = (often == Often::Again).then_some(time);
                let (at, place) = self.timers.room()?;
                *place = Some(Timer { every, next: Some(called.now + u64::from(time)) });
                timer(at).give(values)?
            }
            Call::Queue => {
                let most = values.argument::<u32>(0)? as usize;
                let messages = values.new_list()?;
                let messages = values.keep(messages.into())?;
                let (at, place) = self.queues.room()?;
                *place = Some(Queue { messages, heard: 0, most });
                let object = values.new_handle(Thing::Queue.id(), at.into())?;
                let source = queue(at).give(values)?;
                values.set(object, "input", source)?;
                object.into()
            }
            Call::Send => {
                let at = values.this(Thing::Queue.id())? as usize;
                let queue = self.queues.get(at).and_then(Option::as_ref);
                let queue = queue.filter(|queue| queue.waiting(values) < queue.most);
                let messages = queue.and_then(|queue| queue.all(values));
                if let Some((messages, _)) = messages {
                    values.append(messages, values.given(0).unwrap_or(Value::UNDEFINED))?;
                }
                Value::bool(messages.is_some())
            }
            Call::Cancel => {
                let number = values.this(Thing::Subscription.id())?;
                self.cancel(values, &|one| one.number == number);
                Value::UNDEFINED
            }
        };
        Ok(Reply::Value(value))
    }

    fn idle(&mut self, script: &mut dyn ScriptDoor, now: u64, typed: &Line) -> Result<Idle, Fault> {
        if core::mem::take(&mut self.is_stopped) {
            self.fired(script.values().ok_or(Fault::Busy)?);
            return Ok(Idle::Over);
        }
        if let Some(called) = self.fire(script)? {
            return Ok(called);
        }
        let values = script.values().ok_or(Fault::Busy)?;
        if let Some((source, what)) = self.happened.pop() {
            let item = item(values, what, typed.as_str())?;
            self.happens(values, source, item)?;
            return Ok(Idle::Again);
        }
        let timers = self.timers.iter().zip(0_u8..);
        let next = timers.filter_map(|(timer, at)| Some((timer.as_ref()?.next?, at))).min();
        if core::mem::take(&mut self.was_timer)
            && let Some(heard) = self.hear_queue(script)?
        {
            return Ok(heard);
        }
        if let Some((_, at)) = next.filter(|(next, _)| *next <= now) {
            self.was_timer = true;
            if let Some(Timer { every, next }) = &mut self.timers[usize::from(at)] {
                // One that was late catches up, but it does not ring for all the times that nobody could hear it.
                *next = every.map(|every| (next.unwrap_or(now) + u64::from(every)).max(now));
            }
            self.happens(script.values().ok_or(Fault::Busy)?, timer(at), Value::UNDEFINED)?;
            return Ok(Idle::Again);
        }
        Ok(self.hear_queue(script)?.unwrap_or(Idle::Rest(next.map(|(next, _)| next))))
    }
}
