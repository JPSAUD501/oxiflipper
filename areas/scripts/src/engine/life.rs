// SPDX-License-Identifier: GPL-3.0-only

//! One script, from its first line to its last: what it waits for, what it asked to hear of, and what happened since.

use oxiflipper_design::Line;
use oxiflipper_ports::{Battery, Random};
use oxiflipper_script::{Event, Failure, Fault, Function, Kept, List, Object, Script, Text, Value};

use super::gui::Gui;
use super::host::{Call, Device, Module, Thing};
use super::texts::{Printed, cut};
use crate::name_of;
use crate::work::{Act, Fits, Refusal, Short, Spot, Wrong};

/// How much a script runs before somebody looks whether it has to stop: see [`Script::run`].
pub const SLICE: u32 = 50;

pub type Fails = Failure<Refusal>;

/// What a call gives back, or nothing when the answer comes later.
pub type Reply = Result<Option<Value>, Fails>;

/// What a script reaches while it runs, besides its own things.
pub struct Reach<'a> {
    pub printed: &'a mut Printed,
    pub battery: &'a dyn Battery,
    pub random: &'a dyn Random,
    /// What the person calls the device.
    pub name: &'a str,
}

/// A stack with an end.
pub struct Stack<T, const MOST: usize> {
    all: [Option<T>; MOST],
    count: usize,
}

impl<T, const MOST: usize> Stack<T, MOST> {
    pub const fn new() -> Self {
        Self { all: [const { None }; MOST], count: 0 }
    }

    pub fn push(&mut self, one: T) -> Result<(), Fails> {
        *self.all.get_mut(self.count).ok_or(Failure::Module(Refusal::TooMany))? = Some(one);
        self.count += 1;
        Ok(())
    }

    pub fn pop(&mut self) -> Option<T> {
        let last = self.count.checked_sub(1)?;
        self.count = last;
        self.all[last].take()
    }

    pub fn last(&self) -> Option<&T> {
        self.all[self.count.checked_sub(1)?].as_ref()
    }
}

/// What runs, and what is done with what it comes to.
enum Frame {
    Main,
    /// A file that a script loaded. Its value is the one of the next time that this path is loaded too.
    File(Option<Kept>),
    /// The function of the subscription with this number.
    Callback(u32),
}

/// What a function of the host waits for before it answers.
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the folder in, and there are four of these")]
pub enum Wait {
    /// `event_loop.run`.
    Loop,
    Until(u64),
    /// The person picks a file.
    File {
        folder: Line,
        files: oxiflipper_design::Text<32>,
    },
    /// The person says whether it runs anyway.
    Fits(Fits),
}

/// What is read from the card before the script goes on. It says how far that is, so that it can be left at any point.
pub enum Wants {
    Script { path: Line, at: u64, names: Option<Kept>, is_main: bool },
    Picture(Line),
}

/// Something that can happen, by where that is kept.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Timer(u8),
    Queue(u8),
    View(u8),
    /// "Screen before".
    Before,
    /// What a script sends to itself.
    Custom,
}

impl Source {
    fn number(self) -> u32 {
        match self {
            Self::Timer(at) => u32::from(at),
            Self::Queue(at) => 0x100 | u32::from(at),
            Self::View(at) => 0x200 | u32::from(at),
            Self::Before => 0x300,
            Self::Custom => 0x400,
        }
    }

    fn of(number: u32) -> Self {
        let at = number as u8;
        match number >> 8 {
            0 => Self::Timer(at),
            1 => Self::Queue(at),
            2 => Self::View(at),
            3 => Self::Before,
            _ => Self::Custom,
        }
    }
}

/// How a key was used, as a script hears it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum How {
    Press,
    Release,
    Short,
    Long,
    Repeat,
}

/// What a script hears of something that happened.
#[derive(Clone, Copy, PartialEq)]
pub enum What {
    Nothing,
    Number(f64),
    /// One of several, and how.
    Input {
        index: u32,
        how: How,
    },
    Key {
        key: &'static str,
        how: How,
    },
    Value {
        item: u32,
        value: u32,
    },
    Word(&'static str),
    /// The last thing that was typed, as it is or as the bytes that it says.
    Typed,
    TypedBytes,
}

/// What happened and the script did not hear of yet, the oldest first.
struct Happened {
    all: [Option<(Source, What)>; Self::MOST],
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

/// What came of a turn.
pub enum Step {
    /// There is more to do at once.
    Busy,
    /// Nothing goes on until the person does something, or until this time.
    Rest(Option<u64>),
    Over(Result<(), Fails>),
}

pub struct Life<'m> {
    pub script: Script<'m, Device>,
    pub path: Line,
    /// Milliseconds that it was not paused, up to this turn.
    pub time: u64,
    /// It is lines that the person types, one after the other.
    pub is_try: bool,
    /// Nobody is asked whether it fits.
    pub is_sure: bool,
    pub wants: Option<Wants>,
    pub gui: Gui,
    /// What was typed or picked last.
    pub typed: Line,
    /// What the last mistake of a module is about.
    about: Short,
    frames: Stack<Frame, 8>,
    waits: Stack<Wait, 4>,
    modules: [Option<Kept>; Module::COUNT],
    /// The values of the files that were loaded, by their paths.
    loaded: Kept,
    timers: [Option<Timer>; 16],
    queues: [Option<Queue>; 8],
    subscriptions: [Option<Subscription>; 32],
    /// How many there were.
    subscribed: u32,
    happened: Happened,
    firing: Option<Firing>,
    is_stopped: bool,
    /// Whose turn it is when both have something.
    was_timer: bool,
}

/// Takes a free place in a table.
pub fn room<T>(table: &mut [Option<T>]) -> Result<(u8, &mut Option<T>), Fails> {
    let free = table.iter_mut().enumerate().find(|(_, one)| one.is_none());
    free.map(|(at, one)| (at as u8, one)).ok_or(Failure::Module(Refusal::TooMany))
}

const DONE: Reply = Ok(Some(Value::UNDEFINED));

impl<'m> Life<'m> {
    pub fn new(memory: &'m mut [u8], path: Line) -> Result<Self, Fault> {
        let mut script = Script::new(memory)?;
        let loaded = script.new_object()?;
        let loaded = script.keep(loaded.into())?;
        let mut life = Self {
            script,
            path,
            time: 0,
            is_try: false,
            is_sure: false,
            wants: None,
            gui: Gui::new(),
            typed: Line::default(),
            about: Short::default(),
            frames: Stack::new(),
            waits: Stack::new(),
            modules: [const { None }; Module::COUNT],
            loaded,
            timers: [const { None }; 16],
            queues: [const { None }; 8],
            subscriptions: [const { None }; 32],
            subscribed: 0,
            happened: Happened { all: [None; Happened::MOST], count: 0 },
            firing: None,
            is_stopped: false,
            was_timer: false,
        };
        let path = life.path.clone();
        let path = path.as_str();
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let global = life.script.global();
        for (name, text) in [("__filename", path), ("__dirname", folder)] {
            let text = life.script.new_text(text.as_bytes())?;
            life.script.set(global, name, text)?;
        }
        let console = life.script.module(Thing::Console);
        life.script.set(global, "console", console)?;
        Ok(life)
    }

    /// Its file has to be read, and then it runs.
    pub fn begin(&mut self) -> Result<(), Fault> {
        self.script.open(self.path.as_str().as_bytes())?;
        self.wants = Some(Wants::Script { path: self.path.clone(), at: 0, names: None, is_main: true });
        Ok(())
    }

    /// Runs one line that the person typed, after whatever went wrong with the one before.
    pub fn begin_line(&mut self, line: &str) -> Result<(), Fails> {
        self.script.forgive();
        (self.frames, self.waits, self.wants, self.is_stopped) = (Stack::new(), Stack::new(), None, false);
        self.firing = None;
        self.script.open(b"")?;
        let mut left = line.as_bytes();
        while !left.is_empty() {
            left = &left[self.script.read(left, SLICE)..];
        }
        self.runs()
    }

    /// The file is read, and is what runs now.
    pub fn runs(&mut self) -> Result<(), Fails> {
        let (frame, names) = match self.wants.take() {
            // With names of its own it runs again the next time.
            Some(Wants::Script { names: Some(names), is_main: false, .. }) => (Frame::File(None), Some(names)),
            Some(Wants::Script { path, is_main: false, .. }) => {
                let path = self.script.new_text(path.as_str().as_bytes())?;
                (Frame::File(Some(self.script.keep(path)?)), None)
            }
            _ => (Frame::Main, None),
        };
        self.frames.push(frame)?;
        let object = names.as_ref().and_then(|names| self.script.read_as::<Object>(self.script.kept(names)));
        self.script.start(object);
        if let Some(names) = names {
            self.script.release(names);
        }
        Ok(())
    }

    /// Ends the script because of what a module could not do.
    pub fn fail(&mut self, why: Refusal, about: &str) {
        self.about = cut(about.as_bytes());
        self.script.fail(Failure::Module(why));
    }

    /// The same as an error, for whoever hands it on.
    pub fn refuse(&mut self, why: Refusal, about: &[u8]) -> Fails {
        self.about = cut(about);
        Failure::Module(why)
    }

    pub fn wait(&self) -> Option<&Wait> {
        self.waits.last()
    }

    pub fn is_listening(&self, source: Source) -> bool {
        self.subscriptions.iter().flatten().any(|one| one.source == source)
    }

    pub fn step(&mut self, reach: &mut Reach<'_>) -> Step {
        let result = match self.script.run(SLICE) {
            Event::Paused => Ok(Step::Busy),
            Event::Call(function) => {
                self.about = Short::default();
                self.call(function, reach).map(|answer| {
                    answer.into_iter().for_each(|answer| self.script.answer(answer));
                    Step::Busy
                })
            }
            Event::Dropped(function, number) => {
                self.gone(function, number);
                Ok(Step::Busy)
            }
            Event::Returned(value) => self.returned(value, reach),
            Event::Failed(why) => Ok(Step::Over(Err(why))),
            Event::Idle => self.rest(),
        };
        result.unwrap_or_else(|why| {
            self.script.fail(why);
            Step::Busy
        })
    }

    /// What went wrong, as the person reads it.
    pub fn wrong(&self, why: Fails, has_printed: bool) -> Wrong {
        let about = if self.about.as_str().is_empty() { cut(self.script.subject()) } else { self.about.clone() };
        let spot = |at| {
            let place = self.script.place(at);
            place.map_or_else(Spot::default, |place| {
                let file = super::texts::utf8(place.file);
                Spot { line: place.line, file: oxiflipper_design::Text::of(name_of(file)) }
            })
        };
        let is_early = matches!(
            why,
            Failure::Script(
                Fault::Syntax
                    | Fault::Unsupported
                    | Fault::TooLarge
                    | Fault::LooseEqual
                    | Fault::LooseNotEqual
                    | Fault::MisplacedBreak
                    | Fault::MisplacedContinue
                    | Fault::MisplacedReturn
            )
        );
        Wrong {
            why,
            about,
            at: spot(0),
            callers: core::array::from_fn(|at| spot(at + 1)),
            line: self.line(),
            is_early,
            room: self.script.room() as u32,
            has_printed,
        }
    }

    /// The line of its own file that runs, or that called what does.
    pub fn line(&self) -> u32 {
        // Further up than this nobody finds the way.
        let mut places = (0..64).map_while(|at| self.script.place(at));
        places.find(|place| place.file == self.path.as_str().as_bytes()).map_or(0, |place| place.line)
    }

    fn returned(&mut self, value: Value, reach: &mut Reach<'_>) -> Result<Step, Fails> {
        match self.frames.pop() {
            Some(Frame::Callback(number)) => self.called_back(number, value)?,
            Some(Frame::File(path)) => {
                if let Some(kept) = path {
                    let path = self.script.read_as::<Text>(self.script.kept(&kept));
                    let path: Line = path.map_or_else(Line::default, |path| cut(self.script.text(path)));
                    self.script.release(kept);
                    if let Some(loaded) = self.script.read_as(self.script.kept(&self.loaded)) {
                        self.script.set(loaded, path.as_str(), value)?;
                    }
                }
                self.script.answer(value);
            }
            Some(Frame::Main) | None => {
                if self.is_try && !value.is_nothing() {
                    let Reach { printed, .. } = reach;
                    printed.write(if printed.count() == 0 { b"" } else { b"\n" });
                    // What has no text is not worth an error here.
                    _ = self.script.show(value, &mut |bytes| printed.write(bytes));
                }
                return Ok(Step::Over(Ok(())));
            }
        }
        Ok(Step::Busy)
    }

    /// Nothing runs: the next thing that is due happens.
    fn rest(&mut self) -> Result<Step, Fails> {
        match self.waits.last() {
            Some(Wait::Loop) => {}
            Some(Wait::Until(time)) if self.time < *time => return Ok(Step::Rest(Some(*time))),
            Some(Wait::Until(_)) => return Ok(self.go_on(Value::UNDEFINED)),
            Some(Wait::File { .. } | Wait::Fits(_)) | None => return Ok(Step::Rest(None)),
        }
        if core::mem::take(&mut self.is_stopped) {
            self.fired();
            return Ok(self.go_on(Value::UNDEFINED));
        }
        if self.fire()? {
            return Ok(Step::Busy);
        }
        if let Some((source, what)) = self.happened.pop() {
            let item = self.item(what)?;
            return self.happens(source, item);
        }
        if self.gui.is_due(self.time)
            && let Some(view) = self.gui.current()
        {
            return self.happens(Source::View(view), Value::UNDEFINED);
        }
        let timers = self.timers.iter().zip(0_u8..);
        let timer = timers.filter_map(|(timer, at)| Some((timer.as_ref()?.next?, at))).min();
        let queue = self.queues.iter().flatten().find_map(|queue| self.first(queue));
        let is_due = timer.is_some_and(|(next, _)| next <= self.time);
        if let Some((_, at)) = timer.filter(|_| is_due && !(self.was_timer && queue.is_some())) {
            self.was_timer = true;
            if let Some(Timer { every, next }) = &mut self.timers[usize::from(at)] {
                let time = self.time;
                // One that was late catches up, but it does not ring for all the times that nobody could hear it.
                *next = every.map(|every| (next.unwrap_or(time) + u64::from(every)).max(time));
            }
            return self.happens(Source::Timer(at), Value::UNDEFINED);
        }
        self.was_timer = false;
        for at in 0..self.queues.len() {
            if let Some(message) = self.queues[at].as_ref().and_then(|queue| self.first(queue)) {
                let step = self.happens(Source::Queue(at as u8), message);
                self.take_first(at)?;
                return step;
            }
        }
        let next = timer.map(|(next, _)| next);
        Ok(Step::Rest(next.into_iter().chain(self.gui.due).min()))
    }

    /// The function that waited is done.
    fn go_on(&mut self, value: Value) -> Step {
        self.waits.pop();
        self.script.answer(value);
        Step::Busy
    }

    fn happens(&mut self, source: Source, item: Value) -> Result<Step, Fails> {
        let item = self.script.keep(item)?;
        self.firing = Some(Firing { source, item, next: 0, before: self.subscribed });
        Ok(Step::Busy)
    }

    /// Calls the next function that listens to what happened. Says whether there was one.
    fn fire(&mut self) -> Result<bool, Fails> {
        let Some(firing) = &mut self.firing else { return Ok(false) };
        while let Some(one) = self.subscriptions.get(firing.next) {
            firing.next += 1;
            let Some(one) = one.as_ref().filter(|one| one.source == firing.source && one.number < firing.before) else {
                continue;
            };
            let mut values = [Value::UNDEFINED; 2 + MORE];
            (values[0], values[1]) = (self.script.kept(&one.itself), self.script.kept(&firing.item));
            let more: Option<List> = self.script.read_as(self.script.kept(&one.more));
            let count = more.map_or(0, |more| self.script.length(more).min(MORE));
            if let Some(more) = more {
                (0..count).for_each(|at| values[2 + at] = self.script.element(more, at));
            }
            let callback = self.script.read_as::<Function>(self.script.kept(&one.callback));
            self.frames.push(Frame::Callback(one.number))?;
            if let Some(callback) = callback {
                self.script.call(callback, Value::UNDEFINED, &values[..2 + count]);
            }
            return Ok(true);
        }
        self.fired();
        Ok(false)
    }

    /// Everybody heard it.
    fn fired(&mut self) {
        if let Some(firing) = self.firing.take() {
            self.script.release(firing.item);
        }
    }

    /// A list that the function gives back is what it gets the next time.
    fn called_back(&mut self, number: u32, value: Value) -> Result<(), Fails> {
        let Some(new) = self.script.read_as::<List>(value) else { return Ok(()) };
        // It may have cancelled itself.
        let Some(one) = self.subscriptions.iter_mut().flatten().find(|one| one.number == number) else { return Ok(()) };
        let old: Option<List> = self.script.read_as(self.script.kept(&one.more));
        if old.is_none_or(|old| self.script.length(old) != self.script.length(new)) {
            return Err(Fault::BadArgument(1).into());
        }
        let new = self.script.keep(value)?;
        self.script.release(core::mem::replace(&mut one.more, new));
        Ok(())
    }

    /// The first message that nobody heard yet.
    fn first(&self, queue: &Queue) -> Option<Value> {
        let messages = self.script.read_as::<List>(self.script.kept(&queue.messages))?;
        (queue.heard < self.script.length(messages)).then(|| self.script.element(messages, queue.heard))
    }

    fn take_first(&mut self, at: usize) -> Result<(), Fails> {
        let Some(queue) = &mut self.queues[at] else { return Ok(()) };
        queue.heard += 1;
        // The list only grows, so another one takes its place from time to time.
        if queue.heard < 2 * queue.most.max(8) {
            return Ok(());
        }
        let Some(old) = self.script.read_as::<List>(self.script.kept(&queue.messages)) else { return Ok(()) };
        let new = self.script.new_list()?;
        for place in queue.heard..self.script.length(old) {
            let message = self.script.element(old, place);
            self.script.append(new, message)?;
        }
        let new = self.script.keep(new.into())?;
        self.script.release(core::mem::replace(&mut queue.messages, new));
        queue.heard = 0;
        Ok(())
    }

    /// Something happened outside. Says whether there was room for it.
    pub fn push(&mut self, source: Source, what: What) -> bool {
        self.happened.push(source, what)
    }

    /// The person did something.
    pub fn hear(&mut self, act: Act, typed: &Line) {
        match (act, self.waits.last()) {
            (Act::Anyway, Some(Wait::Fits(_))) => _ = self.go_on(Value::UNDEFINED),
            (Act::Picked(is_there), Some(Wait::File { .. })) => {
                let path =
                    if is_there { self.script.new_text(typed.as_str().as_bytes()) } else { Ok(Value::UNDEFINED) };
                match path {
                    Ok(path) => _ = self.go_on(path),
                    Err(fault) => self.script.fail(fault),
                }
            }
            (Act::Anyway | Act::Picked(_), _) => {}
            (Act::Before, _) => _ = self.push(Source::Before, What::Nothing),
            (act, _) => {
                if act == Act::Typed {
                    self.typed = typed.clone();
                }
                self.hear_view(act);
            }
        }
    }

    /// What a script gets for something that happened.
    fn item(&mut self, what: What) -> Result<Value, Fault> {
        let how = |how| match how {
            How::Press => "press",
            How::Release => "release",
            How::Short => "short",
            How::Long => "long",
            How::Repeat => "repeat",
        };
        let script = &mut self.script;
        let fields = match what {
            What::Nothing => return Ok(Value::UNDEFINED),
            What::Number(number) => return script.new_number(number),
            What::Word(word) => return script.new_text(word.as_bytes()),
            What::Typed => return script.new_text(self.typed.as_str().as_bytes()),
            What::TypedBytes => {
                let typed = self.typed.as_str();
                let mut bytes = [0; crate::work::BYTES];
                let count = typed.len() / 2;
                for (byte, at) in bytes[..count].iter_mut().zip((0..).step_by(2)) {
                    *byte = typed.get(at..at + 2).and_then(|two| u8::from_str_radix(two, 16).ok()).unwrap_or(0);
                }
                return script.new_buffer(&bytes[..count]);
            }
            What::Input { index, how: one } => {
                [("index", script.new_number(index.into())?), ("type", script.new_text(how(one).as_bytes())?)]
            }
            What::Key { key, how: one } => {
                [("key", script.new_text(key.as_bytes())?), ("type", script.new_text(how(one).as_bytes())?)]
            }
            What::Value { item, value } => {
                [("itemIndex", script.new_number(item.into())?), ("valueIndex", script.new_number(value.into())?)]
            }
        };
        let object = script.new_object()?;
        for (name, value) in fields {
            script.set(object, name, value)?;
        }
        Ok(object.into())
    }

    /// No script reaches this any more.
    fn gone(&mut self, function: Call, number: u32) {
        match (function, Source::of(number)) {
            (Call::SourceGone, Source::Timer(at)) => self.timers[usize::from(at)] = None,
            (Call::SourceGone, Source::Queue(at)) => {
                if let Some(queue) = self.queues[usize::from(at)].take() {
                    self.script.release(queue.messages);
                }
            }
            (Call::ViewGone, _) => {
                for at in 0..self.subscriptions.len() {
                    if self.subscriptions[at].as_ref().is_some_and(|one| one.source == Source::View(number as u8)) {
                        self.cancel(at);
                    }
                }
                self.view_gone(number);
            }
            (Call::PictureGone, _) => self.picture_gone(number),
            _ => {}
        }
    }

    pub fn source(&mut self, source: Source) -> Result<Value, Fault> {
        self.script.new_handle(Thing::Source, source.number()).map(Value::from)
    }

    fn cancel(&mut self, at: usize) {
        if let Some(gone) = self.subscriptions[at].take() {
            for kept in [gone.kept, gone.itself, gone.callback, gone.more] {
                self.script.release(kept);
            }
        }
    }

    // What the script calls.

    fn call(&mut self, function: Call, reach: &mut Reach<'_>) -> Reply {
        let value = match function {
            Call::Print(None) => Value::UNDEFINED,
            Call::Print(Some(mark)) => {
                let printed = &mut *reach.printed;
                printed.write(if printed.count() == 0 { b"" } else { b"\n" });
                printed.write(mark.as_bytes());
                for (value, at) in self.script.arguments().zip(0..) {
                    printed.write(if at == 0 { b"" } else { b" " });
                    self.script.show(value, &mut |bytes| printed.write(bytes))?;
                }
                Value::UNDEFINED
            }
            Call::Delay => {
                let time: u32 = self.script.argument(0)?;
                self.waits.push(Wait::Until(self.time + u64::from(time)))?;
                return Ok(None);
            }
            Call::Load => return self.load(),
            Call::Require => self.require()?,
            Call::CheckVersion | Call::CheckFeatures => {
                let fits = if matches!(function, Call::CheckVersion) {
                    self.version()?
                } else {
                    self.lacks()?.map(Fits::Lacks)
                };
                let Some(fits) = fits.filter(|_| !self.is_sure) else { return DONE };
                self.waits.push(Wait::Fits(fits))?;
                return Ok(None);
            }
            Call::DoesVersionFit => Value::bool(self.version()?.is_none()),
            Call::HowVersionFits => {
                let words = match self.version()? {
                    None => "compatible",
                    Some(Fits::Older(..)) => "firmwareTooNew",
                    Some(_) => "firmwareTooOld",
                };
                self.script.new_text(words.as_bytes())?
            }
            Call::HasFeatures => Value::bool(self.lacks()?.is_none()),

            Call::Subscribe => self.subscribe()?,
            Call::Run => {
                self.waits.push(Wait::Loop)?;
                return Ok(None);
            }
            Call::Stop => {
                self.is_stopped = true;
                Value::UNDEFINED
            }
            Call::Timer => {
                let often: oxiflipper_script::OneOf<super::host::Often> = self.script.argument(0)?;
                let time: u32 = self.script.argument(1)?;
                let every = (often.0 == super::host::Often::Again).then_some(time);
                let (at, place) = room(&mut self.timers)?;
                *place = Some(Timer { every, next: Some(self.time + u64::from(time)) });
                self.source(Source::Timer(at))?
            }
            Call::Queue => {
                let most = self.script.argument::<u32>(0)? as usize;
                let messages = self.script.new_list()?;
                let messages = self.script.keep(messages.into())?;
                let (at, place) = room(&mut self.queues)?;
                *place = Some(Queue { messages, heard: 0, most });
                let queue = self.script.new_handle(Thing::Queue, at.into())?;
                let source = self.source(Source::Queue(at))?;
                self.script.set(queue, "input", source)?;
                queue.into()
            }
            Call::Send => {
                let at = self.script.this(Thing::Queue)? as usize;
                let message = self.script.arguments().next().unwrap_or(Value::UNDEFINED);
                let Some(queue) = &self.queues[at] else { return Ok(Some(Value::FALSE)) };
                let messages = self.script.read_as::<List>(self.script.kept(&queue.messages));
                let waiting = messages.filter(|all| self.script.length(*all) - queue.heard < queue.most);
                let Some(messages) = waiting else { return Ok(Some(Value::FALSE)) };
                self.script.append(messages, message)?;
                Value::TRUE
            }
            Call::Cancel => {
                let number = self.script.this(Thing::Subscription)?;
                let place =
                    self.subscriptions.iter().position(|one| one.as_ref().is_some_and(|one| one.number == number));
                place.into_iter().for_each(|at| self.cancel(at));
                Value::UNDEFINED
            }

            Call::Name => self.script.new_text(reach.name.as_bytes())?,
            Call::Model => self.script.new_text(b"Flipper Zero")?,
            Call::Charge => {
                let percent = reach.battery.charge().percent.unwrap_or(0);
                self.script.new_number(percent.into())?
            }

            Call::Math(does) => {
                let number = self.script.argument(0)?;
                self.script.new_number(does(number))?
            }
            Call::MathOfTwo(does) => {
                let (one, other) = (self.script.argument(0)?, self.script.argument(1)?);
                self.script.new_number(does(one, other))?
            }
            Call::IsEqual => {
                let [one, other, most]: [f64; 3] =
                    [self.script.argument(0)?, self.script.argument(1)?, self.script.argument(2)?];
                Value::bool(libm::fabs(one - other) <= most)
            }
            Call::Random => {
                let mut bytes = [0; 4];
                reach.random.fill(&mut bytes);
                self.script.new_number(f64::from(u32::from_le_bytes(bytes)) / 4_294_967_296.0)?
            }
            Call::SourceGone | Call::ViewGone | Call::PictureGone => Value::UNDEFINED,
            _ => return self.call_gui(function),
        };
        Ok(Some(value))
    }

    /// Waits for the person to pick a file.
    pub fn pick(&mut self) -> Reply {
        let (folder, files): (Text, Text) = (self.script.argument(0)?, self.script.argument(1)?);
        let (folder, files) = (cut(self.script.text(folder)), cut(self.script.text(files)));
        self.waits.push(Wait::File { folder, files })?;
        Ok(None)
    }

    /// The whole path of a file that the script names from where it is.
    pub fn path(&mut self, argument: u8) -> Result<Line, Fails> {
        let name: Text = self.script.argument(argument)?;
        let name: Line = cut(self.script.text(name));
        if name.as_str().starts_with('/') {
            return Ok(name);
        }
        let folder = self.path.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
        Ok(Line::from_format(format_args!("{folder}/{}", name.as_str())))
    }

    fn load(&mut self) -> Reply {
        let path = self.path(0)?;
        let names: Option<Object> = self.script.argument(1)?;
        if names.is_none()
            && let Some(loaded) = self.script.read_as::<Object>(self.script.kept(&self.loaded))
        {
            let mut fields = self.script.fields(loaded);
            while let Some((name, value)) = self.script.next_field(&mut fields)? {
                if self.script.text(name) == path.as_str().as_bytes() {
                    return Ok(Some(value));
                }
            }
        }
        let names = names.map(|names| self.script.keep(names.into())).transpose()?;
        self.script.open(path.as_str().as_bytes())?;
        self.wants = Some(Wants::Script { path, at: 0, names, is_main: false });
        Ok(None)
    }

    fn require(&mut self) -> Result<Value, Fails> {
        let name: Text = self.script.argument(0)?;
        let name: Short = cut(self.script.text(name));
        let name = super::host::plain(name.as_str());
        let module = match Module::find(name) {
            None => return Err(self.refuse(Refusal::NoModule, name.as_bytes())),
            Some(Module::Later) => return Err(self.refuse(Refusal::Later, name.as_bytes())),
            Some(module) => module,
        };
        if let Some(there) = &self.modules[module.index()] {
            return Ok(self.script.kept(there));
        }
        let value = match module {
            Module::EventLoop => self.script.module(Thing::EventLoop),
            Module::Pictures => self.script.module(Thing::Pictures),
            Module::Picker => self.script.module(Thing::Picker),
            Module::Math => self.script.module(Thing::Math),
            Module::Views(sort) => self.script.new_handle(Thing::Factory, sort as u32)?.into(),
            Module::Gui => self.dispatcher()?,
            Module::Flipper | Module::Later => {
                let flipper = self.script.new_handle(Thing::Flipper, 0)?;
                let version = self.script.new_list()?;
                for number in [VERSION.0, VERSION.1] {
                    let number = self.script.new_number(number.into())?;
                    self.script.append(version, number)?;
                }
                self.script.set(flipper, "jsSdkVersion", version.into())?;
                flipper.into()
            }
        };
        self.modules[module.index()] = Some(self.script.keep(value)?);
        Ok(value)
    }

    fn subscribe(&mut self) -> Result<Value, Fails> {
        let kept: Value = self.script.argument(0)?;
        let source = self.script.handle(kept, Thing::Source).ok_or(Fault::BadArgument(0))?;
        let callback: Function = self.script.argument(1)?;
        let count = self.script.arguments().skip(2).count();
        if count > MORE {
            return Err(Fault::TooLarge.into());
        }
        let more = self.script.new_list()?;
        for at in 0..count {
            let value = self.script.arguments().nth(2 + at).unwrap_or(Value::UNDEFINED);
            self.script.append(more, value)?;
        }
        let number = self.subscribed;
        // A number has 25 bits there, and nobody subscribes as often as that.
        let itself = self.script.new_handle(Thing::Subscription, number)?;
        let one = Subscription {
            number,
            source: Source::of(source),
            kept: self.script.keep(kept)?,
            itself: self.script.keep(itself.into())?,
            callback: self.script.keep(callback.into())?,
            more: self.script.keep(more.into())?,
        };
        *room(&mut self.subscriptions)?.1 = Some(one);
        self.subscribed += 1;
        Ok(itself.into())
    }

    /// How the version that the script wants is to ours, when they do not fit.
    fn version(&mut self) -> Result<Option<Fits>, Fault> {
        let wanted: (u32, u32) = (self.script.argument(0)?, self.script.argument(1)?);
        let (major, minor) = wanted;
        Ok(match wanted {
            _ if major == VERSION.0 && minor <= VERSION.1 => None,
            _ if wanted > VERSION => Some(Fits::Newer(major, minor)),
            _ => Some(Fits::Older(major, minor)),
        })
    }

    /// The first feature that the script wants and that is not here.
    fn lacks(&mut self) -> Result<Option<Short>, Fault> {
        let is_there = |name: Text| super::host::FEATURES.iter().any(|one| one.as_bytes() == self.script.text(name));
        let wanted: Value = self.script.argument(0)?;
        if let Some(name) = self.script.read_as::<Text>(wanted) {
            return Ok((!is_there(name)).then(|| cut(self.script.text(name))));
        }
        let all: List = self.script.argument(0)?;
        for at in 0..self.script.length(all) {
            let name = self.script.read_as::<Text>(self.script.element(all, at)).ok_or(Fault::BadArgument(0))?;
            if !is_there(name) {
                return Ok(Some(cut(self.script.text(name))));
            }
        }
        Ok(None)
    }
}

/// The version of Momentum's interface for scripts that this is like.
const VERSION: (u32, u32) = (1, 0);
