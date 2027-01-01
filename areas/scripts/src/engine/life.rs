// SPDX-License-Identifier: GPL-3.0-only

//! One script, from its first line to its last: what it waits for, what it asked to hear of, and what happened since.
//!
//! The script itself is in the block of a [`Machine`](super::Machine), and comes in here as a [`ScriptDoor`] for each step.
//! What is kept here has no address of it, so all of this stays as it is while the script lies on the card.

use oxiflipper_design::Line;
use oxiflipper_ports::{Random, Stand};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{
    CallId, Code, Event, Fault, Function, Kept, List, Object, OneOf, Part, ScriptDoor, Text, Value, Values,
};

use super::Ports;
use super::devices::{Called, Devices, Kit, Which};
use super::gui::Gui;
use super::host::{self, Call, Module, Often, Thing, has_feature};
use super::machine::{Extra, Library};
use super::paths::Where;
use super::texts::{Printed, cut};
use oxiflipper_ui::{CardTrouble, Language};

use crate::name_of;
use crate::work::{Act, Fits, Refusal, Short, Spot, Use, Uses, Wrong};

/// How much a script runs before somebody looks whether it has to stop: see [`ScriptDoor::run`].
pub const SLICE: u32 = 50;

/// What comes of a function that the script called.
pub enum Reply {
    Value(Value),
    /// The answer comes when what it waits for is there.
    Later,
    /// The same, and the script can be called meanwhile.
    Parked,
    /// There is no value, and the script stands still until this time.
    At(u64),
    /// It is done in parts, and this was one of them.
    More,
    /// It is asked once more when what the script does not reach any more is gone.
    Tidies,
}

impl<V: Into<Value>> From<V> for Reply {
    fn from(value: V) -> Self {
        Self::Value(value.into())
    }
}

/// What a script reaches while it runs, besides its own things.
pub struct Reach<'a, 'b, 'p> {
    pub printed: &'a mut Printed<'b>,
    pub ports: &'a mut Ports<'p>,
    /// The code that came for it.
    pub kit: &'a Kit,
}

/// A stack with an end.
struct Stack<T, const MOST: usize> {
    all: [Option<T>; MOST],
    count: usize,
}

impl<T, const MOST: usize> Default for Stack<T, MOST> {
    fn default() -> Self {
        Self { all: [const { None }; MOST], count: 0 }
    }
}

impl<T, const MOST: usize> Stack<T, MOST> {
    fn push(&mut self, one: T) -> Result<(), Fault> {
        *self.all.get_mut(self.count).ok_or(Refusal::TooMany.fault())? = Some(one);
        self.count += 1;
        Ok(())
    }

    fn last(&self) -> Option<&T> {
        self.all.get(self.count.checked_sub(1)?)?.as_ref()
    }

    /// Takes out the one that this is true of, from the last one on.
    fn take(&mut self, is_it: impl Fn(&T) -> bool) -> Option<T> {
        let at = self.all.get(..self.count)?.iter().rposition(|one| one.as_ref().is_some_and(&is_it))?;
        let one = self.all.get_mut(at)?.take();
        self.all.get_mut(at..self.count)?.rotate_left(1);
        self.count -= 1;
        one
    }
}

/// Something of the script that this called, and what is done with what it comes to.
struct Frame {
    id: CallId,
    runs: Runs,
}

enum Runs {
    Main,
    /// A file that the script loaded, whose value is the answer for that call. It is also the one of the next time that this
    /// path is loaded, if there is one.
    File(CallId, Option<Kept>),
    /// The function of the subscription with this number.
    Callback(u32),
}

/// What a function of the host waits for before it answers.
pub enum Wait {
    /// `event_loop.run`.
    Loop,
    Until(u64),
    /// The person picks a file, from [`Life::folder`] on.
    File {
        files: oxiflipper_design::Text<32>,
    },
    /// The person says whether it runs anyway.
    Fits(Fits),
    /// The person types a line.
    Line,
}

/// What is needed before the script goes on.
pub enum Wants {
    /// This file of the card has to be read. Without a call it is the script itself, and with a kept path it runs once.
    Script { path: Line, names: Option<Object>, load: Option<(CallId, Option<Kept>)> },
    /// A line that was typed, as a file.
    Line(CallId),
    /// What runs those lines.
    Console,
    /// A part of the library of the engine.
    Part(Part),
    /// Code that is a file of its own.
    Extra(Extra),
    /// The bytes of a picture. It is no code, so nobody reads it but this.
    Picture(Line, CallId),
}

/// How far the file is that it [wants](Life::wants).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Read {
    /// The script is not ready for it.
    Later,
    #[default]
    Due,
    Done,
    /// There is no memory for it.
    NoRoom,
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
    /// One of those that a device has.
    Device(Which, u8),
}

impl Source {
    fn number(self) -> u32 {
        match self {
            Self::Timer(at) => u32::from(at),
            Self::Queue(at) => 0x100 | u32::from(at),
            Self::View(at) => 0x200 | u32::from(at),
            Self::Before => 0x300,
            Self::Custom => 0x400,
            Self::Device(which, at) => (5 + which as u32) << 8 | u32::from(at),
        }
    }

    fn of(number: u32) -> Self {
        let at = number as u8;
        match number >> 8 {
            0 => Self::Timer(at),
            1 => Self::Queue(at),
            2 => Self::View(at),
            3 => Self::Before,
            of => match Which::ALL.get((of as usize).wrapping_sub(5)) {
                Some(which) => Self::Device(*which, at),
                None => Self::Custom,
            },
        }
    }

    pub fn give(self, values: &mut dyn Values) -> Result<Value, Fault> {
        values.new_handle(Thing::Source.id(), self.number()).map(Value::from)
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
    Truth(bool),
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
#[derive(Default)]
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

/// The bytes and the values that anything takes here that has no size of its own.
const ROOM: (usize, usize) = (512, 16);

/// A call of the script that is not done. It may need room first, and that takes steps.
pub(super) struct Asked {
    pub id: CallId,
    call: Call,
    /// For one that is done in parts: how many are done, and the screen that it makes.
    pub done: usize,
    pub view: Option<(u8, Object)>,
}

/// What came of a turn.
pub enum Step {
    /// There is more to do at once.
    Busy,
    /// Nothing goes on until the person does something, or until this time.
    Rest(Option<u64>),
    /// It needs what is in [`Life::wants`].
    Wants,
    /// A device has something to do, which can take long.
    Device(Which, bool),
    /// It waits for a line, and there is none.
    Line,
    /// It is over, and this is what stopped it.
    Over(Option<Fault>),
}

#[derive(Default)]
pub struct Life {
    pub path: Line,
    /// Milliseconds that it was not paused, up to this turn.
    pub time: u64,
    /// It is lines that the person types, one after the other.
    pub is_try: bool,
    /// Nobody is asked whether it fits.
    pub is_sure: bool,
    /// What the page of the script said that it does, before the person said yes.
    pub said: Uses,
    /// What it did not say, and the script wanted.
    pub unsaid: Option<Use>,
    pub wants: Option<Wants>,
    pub read: Read,
    /// The file that it wanted is not there.
    pub is_unopened: bool,
    pub gui: Gui,
    pub devices: Devices,
    /// It ended, and this says whether something was wrong. What is left to do is to end what it began with the device.
    pub has_failed: Option<bool>,
    /// What was typed or picked last.
    pub typed: Line,
    /// The line of "Try code" that runs.
    pub line: Line,
    /// Where the person picks a file.
    pub folder: Line,
    /// The person stopped the last one, so what that one waits for never comes.
    pub is_given_up: bool,
    /// The line of its own file that it stood at when nobody ran it any more.
    pub stands: u32,
    /// What the person did that the script was not told of, the oldest first.
    acts: Stack<Act, 8>,
    asked: Option<Asked>,
    /// The next run looks for room, and does not have to be asked for it again.
    is_looking: bool,
    /// How many runs come back at rest until the host heard of everything that the script does not reach any more.
    tidies: u8,
    frames: Stack<Frame, 8>,
    waits: Stack<(CallId, Wait), 4>,
    modules: [Option<Kept>; Module::COUNT],
    /// The values of the files that were loaded, by their paths.
    loaded: Option<Kept>,
    timers: [Option<Timer>; 16],
    queues: [Option<Queue>; 8],
    subscriptions: [Option<Subscription>; 32],
    /// How many there were.
    subscribed: u32,
    happened: Happened,
    firing: Option<Firing>,
    /// It came to its end, and what it began last is still to be heard.
    is_done: bool,
    is_stopped: bool,
    /// The first line of its file ran.
    has_begun: bool,
    /// Whose turn it is when both have something.
    was_timer: bool,
    chance: Chance,
}

/// Numbers by chance for a script, which can want very many. They begin with one that nobody can guess, and are no secret.
#[derive(Default)]
struct Chance(u32);

impl Chance {
    fn next(&mut self, random: &dyn Random, time: u64) -> u32 {
        if self.0 == 0 {
            let mut bytes = [0; 4];
            let first = random.fill(&mut bytes).map_or(time as u32, |()| u32::from_le_bytes(bytes));
            self.0 = first.max(1);
        }
        // Marsaglia's xorshift, which gives every number but 0 before one comes again.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

/// Takes a free place in a table.
pub fn room<T>(table: &mut [Option<T>]) -> Result<(u8, &mut Option<T>), Fault> {
    let free = table.iter_mut().enumerate().find(|(_, one)| one.is_none());
    free.map(|(at, one)| (at as u8, one)).ok_or(Refusal::TooMany.fault())
}

/// Says what the error of a module is about.
pub fn refuse(values: &mut dyn Values, why: Refusal, about: &str) -> Fault {
    values.blame(about);
    why.fault()
}

/// Ends a script whose engine is not whole.
fn is_not_whole(script: &mut dyn ScriptDoor, file: &str) {
    if let Some(values) = script.values() {
        values.blame(file);
    }
    script.end(Refusal::NoEngineFile.fault());
}

/// All that was given to the function that the script called.
fn arguments(values: &dyn Values) -> impl Iterator<Item = Value> + use<'_> {
    (0..).map_while(|at| values.given(at))
}

impl Life {
    /// The script with this path, or lines that are typed when there is none.
    /// It is of this script from now on, and has nothing of the one before. Each thing begins where it is, because all of them
    /// are more than the stack has room for.
    pub fn begin(&mut self, path: &str, said: Uses) {
        let Self {
            path: own,
            time,
            is_try,
            is_sure,
            said: has_said,
            unsaid,
            wants,
            read,
            is_unopened,
            gui,
            devices,
            has_failed,
            typed,
            line,
            folder,
            is_given_up,
            stands,
            acts,
            asked,
            is_looking,
            tidies,
            frames,
            waits,
            modules,
            loaded,
            timers,
            queues,
            subscriptions,
            subscribed,
            happened,
            firing,
            is_done,
            is_stopped,
            has_begun,
            was_timer,
            chance,
        } = self;
        *own = Line::of(path);
        for text in [typed, line, folder] {
            *text = Line::default();
        }
        (*is_try, *is_sure) = (path.is_empty(), path.is_empty());
        *wants = Some(match path {
            "" => Wants::Console,
            path => Wants::Script { path: Line::of(path), names: None, load: None },
        });
        (*has_said, *unsaid, *has_failed) = (said, None, None);
        (*time, *read, *stands, *tidies, *subscribed) = (0, Read::Due, 0, 0, 0);
        devices.begin(path);
        *gui = Gui::default();
        (acts.count, frames.count, waits.count, happened.count) = (0, 0, 0, 0);
        happened.all.fill(None);
        modules.fill_with(|| None);
        timers.fill_with(|| None);
        queues.fill_with(|| None);
        subscriptions.fill_with(|| None);
        (*asked, *loaded, *firing) = (None, None, None);
        (*is_unopened, *is_given_up, *is_looking) = (false, false, false);
        (*is_done, *is_stopped, *has_begun, *was_timer) = (false, false, false, false);
        *chance = Chance::default();
    }

    /// Takes the script up, with the file that was read for it.
    pub fn takes_up(&mut self, script: &mut dyn ScriptDoor) -> Result<(), Fault> {
        if self.loaded.is_none() {
            self.furnish(script)?;
        }
        if core::mem::take(&mut self.is_given_up) {
            self.gives_up(script);
        }
        match core::mem::replace(&mut self.read, Read::Later) {
            Read::Done => self.goes_on(script),
            Read::NoRoom => {
                // Nor does anything wait for it.
                (self.wants, self.asked) = (None, None);
                _ = self.devices.gives_up();
                return Err(Fault::Memory);
            }
            Read::Later | Read::Due => {}
        }
        Ok(())
    }

    /// Puts what every script finds in its memory, before its first line runs.
    fn furnish(&mut self, script: &mut dyn ScriptDoor) -> Result<(), Fault> {
        Part::ALL.into_iter().for_each(|part| script.offer(part, true));
        let values = script.values().ok_or(Fault::Busy)?;
        let loaded = values.new_object()?;
        self.loaded = Some(values.keep(loaded.into())?);
        let global = values.global();
        values.set(global, "console", Thing::Console.id().into())?;
        let path = self.path.as_str();
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        for (name, text) in [("__filename", path), ("__dirname", folder)] {
            let text = values.new_text(text.as_bytes())?;
            values.set(global, name, text)?;
        }
        Ok(())
    }

    /// The file that it wanted was read, or is not there. The script goes on with that.
    fn goes_on(&mut self, script: &mut dyn ScriptDoor) {
        let is_unopened = core::mem::take(&mut self.is_unopened);
        let runs = match self.wants.take() {
            None => return,
            Some(Wants::Extra(extra)) => return is_not_whole(script, extra.module()),
            Some(Wants::Script { path, load: Some((call, kept)), .. }) if is_unopened => {
                if let Some(values) = script.values() {
                    kept.into_iter().for_each(|kept| values.release(kept));
                    values.blame(path.as_str());
                }
                script.fail(call, Refusal::Unopened.fault());
                return;
            }
            Some(Wants::Script { load: Some((call, kept)), .. }) => Runs::File(call, kept),
            Some(Wants::Line(call)) => Runs::File(call, None),
            Some(Wants::Script { load: None, .. } | Wants::Console) => Runs::Main,
            Some(within @ (Wants::Part(_) | Wants::Picture(..))) => {
                self.wants = Some(within);
                return;
            }
        };
        let id = script.start();
        if let Err(fault) = self.frames.push(Frame { id, runs }) {
            script.end(fault);
        }
    }

    /// Copies the code of a part into the script, or goes on to where there is room for it. A problem is one of the card.
    pub fn takes_part(
        &mut self,
        script: &mut dyn ScriptDoor,
        library: &mut dyn Library,
        here: Stand<'_>,
        part: Part,
    ) -> Result<(), ProblemCode> {
        let Some(size) = library.size(part) else {
            is_not_whole(script, part.file());
            return Ok(());
        };
        let place = match script.room_for_part(size) {
            Ok(Some(place)) => place,
            Ok(None) => {
                (self.wants, self.is_looking) = (Some(Wants::Part(part)), true);
                return Ok(());
            }
            Err(fault) => {
                script.end(fault);
                return Ok(());
            }
        };
        match library.read(here, part, place) {
            Ok(()) => script.start_part(part),
            Err(code) if CardTrouble::of(code).is_some() => return Err(code),
            Err(_) => is_not_whole(script, part.file()),
        }
        Ok(())
    }

    pub fn wait(&self) -> Option<&Wait> {
        self.waits.last().map(|(_, wait)| wait)
    }

    /// Runs this line next, if it waits for one.
    pub fn takes_line(&mut self, line: &Line) {
        if let Some((call, _)) = self.waits.take(|(_, wait)| matches!(wait, Wait::Line)) {
            self.line = line.clone();
            self.wants = Some(Wants::Line(call));
        }
    }

    /// Gives up what the last line waits for, which is an error there.
    fn gives_up(&mut self, script: &mut dyn ScriptDoor) {
        if let Some((call, _)) = self.waits.take(|(_, wait)| !matches!(wait, Wait::Line)) {
            script.fail(call, Refusal::Stopped.fault());
        }
    }

    pub fn is_listening(&self, source: Source) -> bool {
        self.subscriptions.iter().flatten().any(|one| one.source == source)
    }

    pub fn step(&mut self, script: &mut dyn ScriptDoor, reach: &mut Reach<'_, '_, '_>) -> Step {
        let due = self.devices.passes(self.time, reach.kit, reach.ports);
        while let Some((which, at, what)) = self.devices.happened(reach.kit) {
            let source = Source::Device(which, at);
            if self.is_listening(source) {
                // A script that is so slow misses some.
                _ = self.push(source, what);
            }
        }
        let step = if self.is_done { Step::Over(None) } else { self.moves(script, reach) };
        match step {
            Step::Rest(next) => Step::Rest(next.into_iter().chain(due).min()),
            Step::Over(None) | Step::Line => {
                self.is_done = matches!(step, Step::Over(_));
                // A signal in its last line is heard like any other.
                self.devices.stays(self.time, reach.kit).map_or(step, |end| Step::Rest(Some(due.unwrap_or(end))))
            }
            step => step,
        }
    }

    fn moves(&mut self, script: &mut dyn ScriptDoor, reach: &mut Reach<'_, '_, '_>) -> Step {
        if let Some(which) = self.devices.leaves(reach.kit) {
            return Step::Device(which, false);
        }
        let needs = self.devices.needs(reach.kit, script.values().map(|values| &*values));
        if let Some((which, needs)) = needs {
            let has_room = if script.values().is_none() { Ok(false) } else { self.has_room(script, needs.room) };
            match has_room {
                Ok(true) => return Step::Device(which, needs.is_long),
                Ok(false) => {}
                Err(fault) => {
                    if let Some(call) = self.devices.gives_up() {
                        script.fail(call, fault);
                    }
                }
            }
        }
        match &self.wants {
            Some(Wants::Picture(..)) => match self.has_room(script, (super::PICTURE, 8)) {
                Ok(true) => return Step::Wants,
                Ok(false) => {}
                Err(fault) => script.end(fault),
            },
            Some(Wants::Part(_)) => {
                if !core::mem::take(&mut self.is_looking) && script.values().is_some() {
                    return Step::Wants;
                }
            }
            Some(_) if script.ready_to_read() => return Step::Wants,
            _ => {}
        }
        let is_looking = core::mem::take(&mut self.is_looking) || self.tidies > 0;
        let result = if self.wants.is_none() && !is_looking && script.values().is_some() {
            if self.asked.is_some() {
                self.goes_on_with_call(script, reach)
            } else if self.acts.count > 0 {
                self.hears(script)
            } else {
                self.runs(script, reach)
            }
        } else {
            self.runs(script, reach)
        };
        result.unwrap_or_else(|fault| {
            script.end(fault);
            Step::Busy
        })
    }

    #[inline(never)]
    fn runs(&mut self, script: &mut dyn ScriptDoor, reach: &mut Reach<'_, '_, '_>) -> Result<Step, Fault> {
        let event = script.run(SLICE);
        self.has_begun |= matches!(event, Event::Call(..) | Event::Returned(..) | Event::Idle);
        match event {
            Event::Paused { at_rest: true } => self.tidies = self.tidies.saturating_sub(1),
            Event::Paused { at_rest: false } => {}
            Event::Call(id, class, item) => {
                let call = host::call(class, item).ok_or(Refusal::Later.fault())?;
                self.asked = Some(Asked { id, call, done: 0, view: None });
            }
            Event::Dropped(class, number) => {
                let values = script.values().ok_or(Fault::Busy)?;
                if class == Thing::Source.id() {
                    self.source_gone(values, Source::of(number));
                } else if class == Thing::View.id() {
                    self.forget_view(values, number);
                } else if class == Thing::Picture.id() {
                    self.gui.picture_gone(values, number);
                } else if let Some((Which::Storage, _)) = Which::of(class) {
                    self.devices.gone(number);
                }
            }
            Event::Returned(id, value) => return self.returned(script, id, value),
            Event::Left(id) => {
                self.asked.take_if(|asked| asked.id == id);
                self.devices.left(id);
                self.waits.take(|(call, _)| *call == id);
                if let Some(Frame { runs: Runs::File(_, Some(path)), .. }) = self.frames.take(|frame| frame.id == id)
                    && let Some(values) = script.values()
                {
                    values.release(path);
                }
            }
            Event::Needs(part) => self.wants = Some(Wants::Part(part)),
            Event::NeedsCode(code) => self.wants = Some(Wants::Extra(Extra::Code(code))),
            Event::Failed(why) => return Ok(Step::Over(Some(why))),
            Event::Idle if self.tidies > 0 => self.tidies -= 1,
            // It looked for room, and somebody else has to do something now.
            Event::Idle if self.asked.is_some() || self.wants.is_some() => {}
            Event::Idle
                if self.devices.leaves(reach.kit).is_some() || self.devices.needs(reach.kit, None).is_some() => {}
            Event::Idle => return self.rest(script),
        }
        Ok(Step::Busy)
    }

    /// Whether there is so much room. If not, the next run looks for it.
    fn has_room(&mut self, script: &mut dyn ScriptDoor, (bytes, values): (usize, usize)) -> Result<bool, Fault> {
        let has_room = script.room_for(bytes, values)?;
        self.is_looking = !has_room;
        Ok(has_room)
    }

    /// What went wrong, as the person reads it.
    pub fn wrong(&self, script: &mut dyn ScriptDoor, why: Fault, has_printed: bool) -> Wrong {
        let mut about = cut(script.subject());
        if let (Some(thrown), Some(values)) = (script.thrown(), script.values()) {
            about = oxiflipper_design::Text::default();
            // What has no text has only the sentence that something was thrown.
            _ = values.show(thrown, &mut |bytes| {
                super::texts::utf8(bytes).chars().for_each(|letter| _ = about.push(letter));
            });
        }
        let room = script.values().map_or(0, |values| values.room() as u32);
        let spot = |at| {
            let place = script.place(at);
            place.map_or_else(Spot::default, |place| {
                let file = super::texts::utf8(place.file);
                Spot { line: place.line, file: oxiflipper_design::Text::of(name_of(file)) }
            })
        };
        Wrong {
            why,
            about,
            at: spot(0),
            callers: core::array::from_fn(|at| spot(at + 1)),
            line: self.line(script),
            is_early: !self.has_begun && is_of_the_file(why),
            room,
            has_printed,
        }
    }

    /// The line of its own file that runs, or that called what does.
    pub fn line(&self, script: &dyn ScriptDoor) -> u32 {
        // Further up than this nobody finds the way.
        let mut places = (0..64).map_while(|at| script.place(at));
        places.find(|place| place.file == self.path.as_str().as_bytes()).map_or(0, |place| place.line)
    }

    #[inline(never)]
    fn returned(&mut self, script: &mut dyn ScriptDoor, id: CallId, value: Value) -> Result<Step, Fault> {
        let Some(frame) = self.frames.take(|frame| frame.id == id) else { return Ok(Step::Busy) };
        match frame.runs {
            Runs::Callback(number) => {
                self.called_back(script.values().ok_or(Fault::Busy)?, number, value)?;
            }
            Runs::File(call, path) => {
                if let Some(path) = path {
                    let values = script.values().ok_or(Fault::Busy)?;
                    let name = values.read_as::<Text>(values.kept(&path));
                    let name: Line = name.map_or_else(Line::default, |name| cut(values.text(name)));
                    values.release(path);
                    if let Some(loaded) = self.loaded.as_ref().and_then(|kept| values.read_as(values.kept(kept))) {
                        values.set(loaded, name.as_str(), value)?;
                    }
                }
                script.answer(call, value);
            }
            Runs::Main if self.is_try => {
                let console = script.values().ok_or(Fault::Busy)?.read_as::<Function>(value);
                let Some(console) = console else { return Ok(Step::Over(None)) };
                let id = script.call(console, Value::UNDEFINED, &[Thing::Prompt.id().into()])?;
                self.frames.push(Frame { id, runs: Runs::Main })?;
            }
            // What its promises still do comes first, and then nothing runs.
            Runs::Main => {}
        }
        Ok(Step::Busy)
    }

    /// Nothing runs: the next thing that is due happens.
    fn rest(&mut self, script: &mut dyn ScriptDoor) -> Result<Step, Fault> {
        match self.waits.last() {
            Some((_, Wait::Loop)) => {}
            Some((_, Wait::Until(time))) if self.time < *time => return Ok(Step::Rest(Some(*time))),
            Some((_, Wait::Until(_))) => return Ok(self.answers(script, Value::UNDEFINED)),
            Some((_, Wait::Line)) => return Ok(Step::Line),
            Some((_, Wait::File { .. } | Wait::Fits(_))) => return Ok(Step::Rest(None)),
            // What a promise began with a device is still to come.
            None if self.devices.is_busy() => return Ok(Step::Rest(None)),
            None => return Ok(Step::Over(None)),
        }
        if !self.has_room(script, ROOM)? {
            return Ok(Step::Busy);
        }
        if core::mem::take(&mut self.is_stopped) {
            self.fired(script.values().ok_or(Fault::Busy)?);
            return Ok(self.answers(script, Value::UNDEFINED));
        }
        if self.fire(script)? {
            return Ok(Step::Busy);
        }
        let values = script.values().ok_or(Fault::Busy)?;
        if let Some((source, what)) = self.happened.pop() {
            let item = self.item(values, what)?;
            return self.happens(values, source, item);
        }
        if self.gui.is_due(self.time)
            && let Some(view) = self.gui.current()
        {
            return self.happens(values, Source::View(view), Value::UNDEFINED);
        }
        let timers = self.timers.iter().zip(0_u8..);
        let timer = timers.filter_map(|(timer, at)| Some((timer.as_ref()?.next?, at))).min();
        let queue = self.queues.iter().flatten().find_map(|queue| first(values, queue));
        let is_due = timer.is_some_and(|(next, _)| next <= self.time);
        if let Some((_, at)) = timer.filter(|_| is_due && !(self.was_timer && queue.is_some())) {
            self.was_timer = true;
            if let Some(Timer { every, next }) = &mut self.timers[usize::from(at)] {
                let time = self.time;
                // One that was late catches up, but it does not ring for all the times that nobody could hear it.
                *next = every.map(|every| (next.unwrap_or(time) + u64::from(every)).max(time));
            }
            return self.happens(values, Source::Timer(at), Value::UNDEFINED);
        }
        self.was_timer = false;
        for at in 0..self.queues.len() {
            let Some(queue) = &mut self.queues[at] else { continue };
            let Some(message) = first(values, queue) else { continue };
            queue.heard += 1;
            // The list only grows, so another one takes its place from time to time.
            if queue.heard >= 2 * queue.most.max(8) {
                let room = (ROOM.0 + 16 * waiting(values, queue), ROOM.1);
                if !script.room_for(room.0, room.1)? {
                    queue.heard -= 1;
                    self.is_looking = true;
                    return Ok(Step::Busy);
                }
                shorten(script.values().ok_or(Fault::Busy)?, queue)?;
            }
            return self.happens(script.values().ok_or(Fault::Busy)?, Source::Queue(at as u8), message);
        }
        let next = timer.map(|(next, _)| next);
        Ok(Step::Rest(next.into_iter().chain(self.gui.due).min()))
    }

    /// What the last function waited for is there.
    fn answers(&mut self, script: &mut dyn ScriptDoor, value: Value) -> Step {
        if let Some((call, _)) = self.waits.take(|_| true) {
            script.answer(call, value);
        }
        Step::Busy
    }

    fn happens(&mut self, values: &mut dyn Values, source: Source, item: Value) -> Result<Step, Fault> {
        let item = values.keep(item)?;
        self.firing = Some(Firing { source, item, next: 0, before: self.subscribed });
        Ok(Step::Busy)
    }

    /// Calls the next function that listens to what happened. Says whether there was one.
    fn fire(&mut self, script: &mut dyn ScriptDoor) -> Result<bool, Fault> {
        let Some(firing) = &mut self.firing else { return Ok(false) };
        let values = script.values().ok_or(Fault::Busy)?;
        while let Some(one) = self.subscriptions.get(firing.next) {
            firing.next += 1;
            let Some(one) = one.as_ref().filter(|one| one.source == firing.source && one.number < firing.before) else {
                continue;
            };
            let mut given = [Value::UNDEFINED; 2 + MORE];
            (given[0], given[1]) = (values.kept(&one.itself), values.kept(&firing.item));
            let more: Option<List> = values.read_as(values.kept(&one.more));
            let count = more.map_or(0, |more| values.length(more).min(MORE));
            if let Some(more) = more {
                (0..count).for_each(|at| given[2 + at] = values.element(more, at));
            }
            let Some(callback) = values.read_as::<Function>(values.kept(&one.callback)) else { continue };
            let number = one.number;
            let id = script.call(callback, Value::UNDEFINED, &given[..2 + count])?;
            self.frames.push(Frame { id, runs: Runs::Callback(number) })?;
            return Ok(true);
        }
        self.fired(values);
        Ok(false)
    }

    /// Everybody heard it.
    fn fired(&mut self, values: &mut dyn Values) {
        if let Some(firing) = self.firing.take() {
            values.release(firing.item);
        }
    }

    /// A list that the function gives back is what it gets the next time.
    fn called_back(&mut self, values: &mut dyn Values, number: u32, value: Value) -> Result<(), Fault> {
        let Some(new) = values.read_as::<List>(value) else { return Ok(()) };
        // It may have cancelled itself.
        let Some(one) = self.subscriptions.iter_mut().flatten().find(|one| one.number == number) else { return Ok(()) };
        let old: Option<List> = values.read_as(values.kept(&one.more));
        if old.is_none_or(|old| values.length(old) != values.length(new)) {
            return Err(Fault::BadArgument(1));
        }
        let new = values.keep(value)?;
        values.release(core::mem::replace(&mut one.more, new));
        Ok(())
    }

    /// Something happened outside. Says whether there was room for it.
    pub fn push(&mut self, source: Source, what: What) -> bool {
        self.happened.push(source, what)
    }

    /// The person did something. The script hears of it as soon as it stands still.
    pub fn hear(&mut self, act: Act, typed: &Line) {
        match act {
            Act::Before => _ = self.push(Source::Before, What::Nothing),
            act => {
                if matches!(act, Act::Typed | Act::Picked(true)) {
                    self.typed = typed.clone();
                }
                // Nobody does so much between two steps of a script.
                _ = self.acts.push(act);
            }
        }
    }

    #[inline(never)]
    fn hears(&mut self, script: &mut dyn ScriptDoor) -> Result<Step, Fault> {
        let rows = self.gui.seen().map_or(0, |(at, _)| script.values().map_or(0, |values| self.gui.count(values, at)));
        if !self.has_room(script, (ROOM.0 + 16 * rows, ROOM.1))? {
            return Ok(Step::Busy);
        }
        self.acts.all.rotate_left(1);
        self.acts.count -= 1;
        let Some(act) = self.acts.all.last_mut().and_then(Option::take) else { return Ok(Step::Busy) };
        match (act, self.wait()) {
            (Act::Anyway, Some(Wait::Fits(_))) => _ = self.answers(script, Value::UNDEFINED),
            (Act::Picked(is_there), Some(Wait::File { .. })) => {
                let values = script.values().ok_or(Fault::Busy)?;
                let path = if is_there { values.new_text(self.typed.as_str().as_bytes())? } else { Value::UNDEFINED };
                self.answers(script, path);
            }
            (Act::Anyway | Act::Picked(_), _) => {}
            (act, _) => self.hear_view(script.values().ok_or(Fault::Busy)?, act)?,
        }
        Ok(Step::Busy)
    }

    /// What a script gets for something that happened.
    fn item(&self, values: &mut dyn Values, what: What) -> Result<Value, Fault> {
        let how = |how| match how {
            How::Press => "press",
            How::Release => "release",
            How::Short => "short",
            How::Long => "long",
            How::Repeat => "repeat",
        };
        let fields = match what {
            What::Nothing => return Ok(Value::UNDEFINED),
            What::Truth(is_so) => return Ok(Value::bool(is_so)),
            What::Number(number) => return values.new_number(number),
            What::Word(word) => return values.new_text(word.as_bytes()),
            What::Typed => return values.new_text(self.typed.as_str().as_bytes()),
            What::TypedBytes => {
                let typed = self.typed.as_str();
                let mut bytes = [0; crate::work::BYTES];
                let count = (typed.len() / 2).min(bytes.len());
                for (byte, at) in bytes[..count].iter_mut().zip((0..).step_by(2)) {
                    *byte = typed.get(at..at + 2).and_then(|two| u8::from_str_radix(two, 16).ok()).unwrap_or(0);
                }
                return values.new_buffer(&bytes[..count]);
            }
            What::Input { index, how: one } => {
                [("index", values.new_number(index.into())?), ("type", values.new_text(how(one).as_bytes())?)]
            }
            What::Key { key, how: one } => {
                [("key", values.new_text(key.as_bytes())?), ("type", values.new_text(how(one).as_bytes())?)]
            }
            What::Value { item, value } => {
                [("itemIndex", values.new_number(item.into())?), ("valueIndex", values.new_number(value.into())?)]
            }
        };
        let object = values.new_object()?;
        for (name, value) in fields {
            values.set(object, name, value)?;
        }
        Ok(object.into())
    }

    /// No script reaches this any more.
    fn source_gone(&mut self, values: &mut dyn Values, source: Source) {
        match source {
            Source::Timer(at) => self.timers[usize::from(at)] = None,
            Source::Queue(at) => {
                if let Some(queue) = self.queues[usize::from(at)].take() {
                    values.release(queue.messages);
                }
            }
            _ => {}
        }
    }

    fn forget_view(&mut self, values: &mut dyn Values, number: u32) {
        for at in 0..self.subscriptions.len() {
            if self.subscriptions[at].as_ref().is_some_and(|one| one.source == Source::View(number as u8)) {
                self.cancel(values, at);
            }
        }
        self.gui.view_gone(values, number);
    }

    fn cancel(&mut self, values: &mut dyn Values, at: usize) {
        if let Some(gone) = self.subscriptions[at].take() {
            for kept in [gone.kept, gone.itself, gone.callback, gone.more] {
                values.release(kept);
            }
        }
    }

    // What the script calls.

    #[inline(never)]
    fn goes_on_with_call(&mut self, script: &mut dyn ScriptDoor, reach: &mut Reach<'_, '_, '_>) -> Result<Step, Fault> {
        let Some(mut asked) = self.asked.take() else { return Ok(Step::Busy) };
        let room = match (asked.call, script.values()) {
            // The engine has room for so little at every call.
            (Call::Print | Call::Warn | Call::Log | Call::Delay, _) => (0, 0),
            (Call::Math(_) | Call::MathOfTwo(_) | Call::Curve(..), _) => (0, 0),
            (Call::Send, Some(values)) => (8 * self.messages(values), 1),
            (call, Some(values)) => self.gui.room_for(values, call, &asked).unwrap_or(ROOM),
            (_, None) => ROOM,
        };
        let id = asked.id;
        match self.has_room(script, room) {
            Ok(true) => {}
            Ok(false) => {
                self.asked = Some(asked);
                return Ok(Step::Busy);
            }
            Err(fault) => {
                script.fail(id, fault);
                return Ok(Step::Busy);
            }
        }
        match self.call(script.values().ok_or(Fault::Busy)?, &mut asked, reach) {
            Ok(Reply::Value(value)) => _ = script.answer(id, value),
            Ok(Reply::Later) => {}
            Ok(Reply::At(time)) => {
                if let Err(fault) = self.waits.push((id, Wait::Until(time))) {
                    script.fail(id, fault);
                }
            }
            Ok(Reply::Parked) => _ = script.park(id),
            Ok(Reply::More) => self.asked = Some(asked),
            Ok(Reply::Tidies) => {
                asked.done = 1;
                self.asked = Some(asked);
                script.collect();
                // One that finds it, and one after the last that the host hears of.
                self.tidies = 2;
            }
            // A script that goes on where the person did not say yes could try it again and again.
            Err(fault) if self.unsaid.is_some() => script.end(fault),
            Err(fault) => _ = script.fail(id, fault),
        }
        Ok(Step::Busy)
    }

    /// How long the list is where the script wants to send one more message.
    fn messages(&self, values: &dyn Values) -> usize {
        let at = values.this(Thing::Queue.id()).ok();
        let queue = at.and_then(|at| self.queues.get(at as usize)?.as_ref());
        queue.map_or(0, |queue| waiting(values, queue) + queue.heard)
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        asked: &mut Asked,
        reach: &mut Reach<'_, '_, '_>,
    ) -> Result<Reply, Fault> {
        let value = match asked.call {
            Call::Log => Value::UNDEFINED,
            Call::Print | Call::Warn | Call::WrongLine => {
                let mark = if matches!(asked.call, Call::Print) { "" } else { "! " };
                reach.printed.new_line(mark);
                for (value, at) in arguments(values).zip(0..) {
                    reach.printed.write(if at == 0 { b"" } else { b" " });
                    values.show(value, &mut |bytes| reach.printed.write(bytes))?;
                }
                Value::UNDEFINED
            }
            Call::SaidLine => {
                if let Some(value) = values.given(0).filter(|value| !value.is_nothing()) {
                    reach.printed.new_line("");
                    // What has no text is not worth an error here.
                    _ = values.show(value, &mut |bytes| reach.printed.write(bytes));
                }
                Value::UNDEFINED
            }
            Call::NextLine => return self.waits(asked, Wait::Line),
            Call::Delay => {
                let time: u32 = values.argument(0)?;
                return self.waits(asked, Wait::Until(self.time + u64::from(time)));
            }
            Call::Load => return self.load(values, asked),
            Call::Require => match self.require(values, reach.kit)? {
                Some(value) => value,
                None => return Ok(Reply::More),
            },
            Call::CheckVersion | Call::CheckFeatures => {
                let fits = if matches!(asked.call, Call::CheckVersion) {
                    version(values)?
                } else {
                    lacks(values)?.map(Fits::Lacks)
                };
                match fits.filter(|_| !self.is_sure) {
                    Some(fits) => return self.waits(asked, Wait::Fits(fits)),
                    None => Value::UNDEFINED,
                }
            }
            Call::DoesVersionFit => Value::bool(version(values)?.is_none()),
            Call::HowVersionFits => {
                let words = match version(values)? {
                    None => "compatible",
                    Some(Fits::Older(..)) => "firmwareTooNew",
                    Some(_) => "firmwareTooOld",
                };
                values.new_text(words.as_bytes())?
            }
            Call::HasFeatures => Value::bool(lacks(values)?.is_none()),

            Call::Subscribe => self.subscribe(values)?,
            Call::Run => {
                self.waits.push((asked.id, Wait::Loop))?;
                return Ok(Reply::Parked);
            }
            Call::Stop => {
                self.is_stopped = true;
                Value::UNDEFINED
            }
            Call::Timer => {
                let often: OneOf<Often> = values.argument(0)?;
                let time: u32 = values.argument(1)?;
                let every = (often.0 == Often::Again).then_some(time);
                let (at, place) = room(&mut self.timers)?;
                *place = Some(Timer { every, next: Some(self.time + u64::from(time)) });
                Source::Timer(at).give(values)?
            }
            Call::Queue => {
                let most = values.argument::<u32>(0)? as usize;
                let messages = values.new_list()?;
                let messages = values.keep(messages.into())?;
                let (at, place) = room(&mut self.queues)?;
                *place = Some(Queue { messages, heard: 0, most });
                let queue = values.new_handle(Thing::Queue.id(), at.into())?;
                let source = Source::Queue(at).give(values)?;
                values.set(queue, "input", source)?;
                queue.into()
            }
            Call::Send => {
                let at = values.this(Thing::Queue.id())? as usize;
                let message = values.given(0).unwrap_or(Value::UNDEFINED);
                let queue = self.queues.get(at).and_then(Option::as_ref);
                let queue = queue.filter(|queue| waiting(values, queue) < queue.most);
                let messages = queue.and_then(|queue| values.read_as::<List>(values.kept(&queue.messages)));
                if let Some(messages) = messages {
                    values.append(messages, message)?;
                }
                Value::bool(messages.is_some())
            }
            Call::Cancel => {
                let number = values.this(Thing::Subscription.id())?;
                let place =
                    self.subscriptions.iter().position(|one| one.as_ref().is_some_and(|one| one.number == number));
                place.into_iter().for_each(|at| self.cancel(values, at));
                Value::UNDEFINED
            }

            Call::Name => values.new_text(reach.ports.name.as_bytes())?,
            // Momentum has no such function, so a script asks whether it is there.
            Call::Language => {
                let code = match reach.ports.language {
                    Language::English => "en",
                    Language::Portuguese => "pt",
                };
                values.new_text(code.as_bytes())?
            }
            Call::Model => values.new_text(b"Flipper Zero")?,
            Call::Charge => {
                let percent = reach.ports.battery.charge().percent.unwrap_or(0);
                values.new_number(percent.into())?
            }

            Call::Math(does) => {
                let number = values.argument(0)?;
                values.new_number(does(number))?
            }
            Call::MathOfTwo(does) => {
                let (one, other) = (values.argument(0)?, values.argument(1)?);
                values.new_number(does(one, other))?
            }
            Call::Curve(which, count) => {
                let number = values.argument(0)?;
                let other = if count > 1 { values.argument(1)? } else { 0.0 };
                let Some(curves) = reach.kit.curves else {
                    self.wants = Some(Wants::Extra(Extra::Code(Code::Curves)));
                    return Ok(Reply::More);
                };
                values.new_number(curves(which, number, other))?
            }
            Call::IsEqual => {
                let [one, other, most]: [f64; 3] = [values.argument(0)?, values.argument(1)?, values.argument(2)?];
                Value::bool(libm::fabs(one - other) <= most)
            }
            Call::Random => {
                let number = self.chance.next(reach.ports.random, self.time);
                values.new_number(f64::from(number) / 4_294_967_296.0)?
            }

            Call::Device(which, class, item) => {
                let does = self.devices.wants(which, reach.kit, class, item);
                self.is_said(values, does, which.name())?;
                let called = Called { class, item, now: self.time, is_tidy: asked.done > 0 };
                return self.devices.call(which, asked.id, values, called, reach.kit, reach.ports);
            }

            Call::PickFile => {
                let (folder, files): (Text, Text) = (values.argument(0)?, values.argument(1)?);
                self.folder = cut(values.text(folder));
                return self.waits(asked, Wait::File { files: cut(values.text(files)) });
            }
            Call::LoadPicture => return self.load_picture(values, asked),
            Call::SendCustom => {
                let number: f64 = values.argument(0)?;
                Value::bool(self.push(Source::Custom, What::Number(number)))
            }
            call => return self.gui.call(values, call, asked, self.time),
        };
        Ok(Reply::Value(value))
    }

    fn waits(&mut self, asked: &Asked, wait: Wait) -> Result<Reply, Fault> {
        self.waits.push((asked.id, wait))?;
        Ok(Reply::Later)
    }

    #[inline(never)]
    fn load_picture(&mut self, values: &dyn Values, asked: &Asked) -> Result<Reply, Fault> {
        self.wants = Some(Wants::Picture(self.path(values)?, asked.id));
        Ok(Reply::Later)
    }

    /// The whole path of a file that the script names from where it is.
    fn path(&self, values: &dyn Values) -> Result<Line, Fault> {
        let name: Text = values.argument(0)?;
        let name = super::texts::utf8(values.text(name));
        let mut path = Line::default();
        if !name.starts_with('/') {
            let folder = self.path.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
            path.push_all(folder);
            path.push('/');
        }
        path.push_all(name.strip_prefix("./").unwrap_or(name));
        if is_secret(path.as_str()) {
            return Err(Refusal::Unopened.fault());
        }
        Ok(path)
    }

    #[inline(never)]
    fn load(&mut self, values: &mut dyn Values, asked: &Asked) -> Result<Reply, Fault> {
        let path = self.path(values)?;
        let names: Option<Object> = values.argument(1)?;
        if self.frames.count == self.frames.all.len() {
            return Err(Refusal::TooMany.fault());
        }
        let mut kept = None;
        if names.is_none() {
            // With names of its own it runs again each time.
            let loaded = self.loaded.as_ref().and_then(|kept| values.read_as::<Object>(values.kept(kept)));
            if let Some(loaded) = loaded {
                let value = values.get(loaded, path.as_str())?;
                if value != Value::UNDEFINED {
                    return Ok(Reply::Value(value));
                }
            }
            let path = values.new_text(path.as_str().as_bytes())?;
            kept = Some(values.keep(path)?);
        }
        self.wants = Some(Wants::Script { path, names, load: Some((asked.id, kept)) });
        Ok(Reply::Later)
    }

    /// Ends a script that is about to do what its page did not say before the person said yes.
    fn is_said(&mut self, values: &mut dyn Values, does: Option<Use>, about: &str) -> Result<(), Fault> {
        let Some(one) = does.filter(|one| one.needs_yes() && !self.said.have(*one)) else { return Ok(()) };
        self.unsaid = Some(one);
        Err(refuse(values, Refusal::Unsaid, about))
    }

    /// None when the code of the module has to come first.
    fn require(&mut self, values: &mut dyn Values, kit: &Kit) -> Result<Option<Value>, Fault> {
        let name: Text = values.argument(0)?;
        let name: Short = cut(values.text(name));
        let name = host::plain(name.as_str());
        let Some(module) = Module::find(name) else { return Err(refuse(values, Refusal::NoModule, name)) };
        if matches!(module, Module::Device(which) if !which.is_here()) {
            return Err(refuse(values, Refusal::Later, name));
        }
        self.is_said(values, Use::of(name), name)?;
        if let Some(there) = &self.modules[module.index()] {
            return Ok(Some(values.kept(there)));
        }
        let value = match module {
            Module::Device(which) => match self.devices.module(which, kit, values)? {
                Some(value) => value,
                None => {
                    self.wants = Some(Wants::Extra(Extra::Device(which)));
                    return Ok(None);
                }
            },
            Module::EventLoop => Thing::EventLoop.id().into(),
            Module::Pictures => Thing::Pictures.id().into(),
            Module::Picker => Thing::Picker.id().into(),
            Module::Math => Thing::Math.id().into(),
            Module::Views(sort) => values.new_handle(Thing::Factory.id(), sort as u32)?.into(),
            Module::Gui => self.gui.dispatcher(values)?,
            Module::Flipper => {
                let flipper = values.new_handle(Thing::Flipper.id(), 0)?;
                let version = values.new_list()?;
                for number in [VERSION.0, VERSION.1] {
                    let number = values.new_number(number.into())?;
                    values.append(version, number)?;
                }
                values.set(flipper, "jsSdkVersion", version.into())?;
                flipper.into()
            }
        };
        self.modules[module.index()] = Some(values.keep(value)?);
        Ok(Some(value))
    }

    fn subscribe(&mut self, values: &mut dyn Values) -> Result<Value, Fault> {
        let kept: Value = values.argument(0)?;
        let source = values.handle(kept, Thing::Source.id()).ok_or(Fault::BadArgument(0))?;
        let callback: Function = values.argument(1)?;
        let count = arguments(values).skip(2).count();
        if count > MORE {
            return Err(Fault::TooLarge);
        }
        let more = values.new_list()?;
        for at in 0..count {
            values.append(more, values.given(2 + at).unwrap_or(Value::UNDEFINED))?;
        }
        let number = self.subscribed;
        // A number has 25 bits there, and nobody subscribes as often as that.
        let itself = values.new_handle(Thing::Subscription.id(), number)?;
        let (_, place) = room(&mut self.subscriptions)?;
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
}

/// Apart, because a place takes as much of the stack as the path.
#[inline(never)]
fn is_secret(path: &str) -> bool {
    let mut place = Where::NOWHERE;
    place.set(path.as_bytes()).is_ok() && place.is_secret()
}

/// The first message that nobody heard yet.
fn first(values: &dyn Values, queue: &Queue) -> Option<Value> {
    let messages = values.read_as::<List>(values.kept(&queue.messages))?;
    (queue.heard < values.length(messages)).then(|| values.element(messages, queue.heard))
}

/// Another list for a queue, without what was heard.
fn shorten(values: &mut dyn Values, queue: &mut Queue) -> Result<(), Fault> {
    let Some(old) = values.read_as::<List>(values.kept(&queue.messages)) else { return Ok(()) };
    let new = values.new_list()?;
    for place in queue.heard..values.length(old) {
        values.append(new, values.element(old, place))?;
    }
    let new = values.keep(new.into())?;
    values.release(core::mem::replace(&mut queue.messages, new));
    queue.heard = 0;
    Ok(())
}

/// How many messages nobody heard yet.
fn waiting(values: &dyn Values, queue: &Queue) -> usize {
    let messages = values.read_as::<List>(values.kept(&queue.messages));
    messages.map_or(0, |messages| values.length(messages).saturating_sub(queue.heard))
}

/// Whether it is about how a file is written, and not about what it did.
pub const fn is_of_the_file(why: Fault) -> bool {
    matches!(
        why,
        Fault::Syntax
            | Fault::Unsupported(_)
            | Fault::TooLarge
            | Fault::Twice
            | Fault::Changed
            | Fault::MisplacedBreak
            | Fault::MisplacedContinue
            | Fault::MisplacedReturn
    )
}

/// How the version that the script wants is to ours, when they do not fit.
fn version(values: &dyn Values) -> Result<Option<Fits>, Fault> {
    // Below 0 is older than anything, and no error.
    let number = |at| values.argument(at).map(|number: f64| number as u32);
    let wanted = (number(0)?, number(1)?);
    let (major, minor) = wanted;
    Ok(match wanted {
        _ if major == VERSION.0 && minor <= VERSION.1 => None,
        _ if wanted > VERSION => Some(Fits::Newer(major, minor)),
        _ => Some(Fits::Older(major, minor)),
    })
}

/// The first feature that the script wants and that is not here.
fn lacks(values: &dyn Values) -> Result<Option<Short>, Fault> {
    let is_there = |name: Text| has_feature(values.text(name));
    let wanted: Value = values.argument(0)?;
    if let Some(name) = values.read_as::<Text>(wanted) {
        return Ok((!is_there(name)).then(|| cut(values.text(name))));
    }
    let all: List = values.argument(0)?;
    for at in 0..values.length(all) {
        let name = values.read_as::<Text>(values.element(all, at)).ok_or(Fault::BadArgument(0))?;
        if !is_there(name) {
            return Ok(Some(cut(values.text(name))));
        }
    }
    Ok(None)
}

/// The version of Momentum's interface for scripts that this is like.
const VERSION: (u32, u32) = (1, 0);
