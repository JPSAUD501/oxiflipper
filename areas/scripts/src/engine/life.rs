// SPDX-License-Identifier: GPL-3.0-only

//! One script, from its first line to its last: what it waits for, and what it asked for and does not have yet.
//!
//! The script itself is in the block of a [`Machine`](super::Machine), and comes in here as a [`ScriptDoor`] for each step.
//! What is kept here has no address of it, so all of this stays as it is while the script lies on the card.
//!
//! This is always there. So it only has what every script needs, and all that one asks for with `require` is a
//! [module](super::devices), also its screens and its events.

use oxiflipper_design::Line;
use oxiflipper_ports::Stand;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{
    CallId, ClassId, Code, Event, Fault, Function, Kept, Object, Part, ScriptDoor, Text, Value, Values,
};

use super::Ports;
use super::devices::{Called, Devices, Kit, ROOM, Which, sooner};
use super::host::{self, Call, Thing};
use super::machine::{Extra, Library};
use super::paths::Where;
use super::room::Room;
use super::texts::{Printed, apart, cut, letters, utf8};
use oxiflipper_ui::CardTrouble;

use crate::name_of;
use crate::names::plain;
use crate::work::{Act, Fits, Refusal, Said, Short, Spot, Use, Uses, Wrong};

/// How much a script runs before somebody looks whether it has to stop: see [`ScriptDoor::run`].
pub const SLICE: u32 = 50;

/// What comes of a function that the script called.
pub enum Reply {
    Value(Value),
    /// The answer comes when the job of the module is done.
    Later,
    /// It comes when that is over.
    Waits(Wait),
    /// It is done in parts, and this was one of them.
    More,
    /// It is asked once more when this code is there.
    Needs(Extra),
    /// It is asked once more when what the script does not reach any more is gone.
    Tidies,
}

impl<V: Into<Value>> From<V> for Reply {
    fn from(value: V) -> Self {
        Self::Value(value.into())
    }
}

/// What a script stands still for, without a job of a module.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// For all that it listens to, and it is called meanwhile.
    Loop,
    Until(u64),
    /// The person says whether it runs anyway: see [`Life::fits`].
    Fits,
    /// The person types a line.
    Line,
}

/// What came of a [loop](super::devices::Device::idle).
pub enum Idle {
    /// It called a function of the script, and this is its own number for that.
    Called(CallId, u32),
    /// Something is on its way.
    Again,
    /// There has to be room first, which the script looks for.
    Looks,
    /// The loop is over.
    Over,
    /// Nothing is due before this time.
    Rest(Option<u64>),
}

/// What a script reaches while it runs, besides its own things.
pub struct Reach<'a, 'p> {
    pub printed: &'a mut Printed,
    pub ports: &'a mut Ports<'p>,
    /// The code that came for it.
    pub kit: &'a Kit,
}

/// A call between the script and the host that is not over, with what is done when it is.
struct Open {
    id: CallId,
    of: Opened,
}

enum Opened {
    Main,
    /// A file that the script loaded, whose value is the answer for that call. It is also the one of the next time that this
    /// path is loaded, if there is one.
    File(CallId, Option<Kept>),
    /// What the [loop](Idle::Called) called with this number.
    Callback(u32),
    /// The script called, and waits.
    Waits(Wait),
}

/// The open calls, the last one at the end.
#[derive(Default)]
pub(super) struct Calls {
    all: [Option<Open>; 12],
    pub(super) count: usize,
}

impl Calls {
    fn push(&mut self, id: CallId, of: Opened) -> Result<(), Fault> {
        *self.all.get_mut(self.count).ok_or(Refusal::TooMany.fault())? = Some(Open { id, of });
        self.count += 1;
        Ok(())
    }

    /// Takes out the last one that this is true of.
    fn take(&mut self, is_it: &dyn Fn(&Open) -> bool) -> Option<Open> {
        let at = self.all.iter().rposition(|one| one.as_ref().is_some_and(is_it))?;
        let one = self.all[at].take();
        self.all[at..].rotate_left(1);
        self.count -= 1;
        one
    }
}

/// What is needed before the script goes on.
pub enum Wants {
    /// The script itself has to be read.
    Script,
    /// The file [`Life::file`] of the card. With names it runs each time, and with a kept path only once.
    File { call: CallId, names: Option<Object>, path: Option<Kept> },
    /// The line [`Life::file`] that was typed, as a file.
    Line(CallId),
    /// What runs those lines.
    Console,
    /// A part of the library of the engine.
    Part(Part),
    /// Code that is a file of its own.
    Extra(Extra),
}

/// How far the file is that it [wants](Life::wants).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Read {
    /// The script is not ready for it.
    #[default]
    Later,
    Due,
    Done,
    /// It is not there.
    Unopened,
    /// There is no memory for it.
    NoRoom,
}

/// Something that can happen: which of those that a module has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub of: Which,
    pub at: u8,
}

impl Source {
    /// "Screen before".
    pub const BEFORE: Self = Self::view(32);
    /// What a script sends to itself.
    pub const CUSTOM: Self = Self::view(33);

    /// What the person does on the screen with this number.
    pub const fn view(at: u8) -> Self {
        Self { of: Which::Gui, at }
    }

    pub fn of(number: u32) -> Self {
        Self { of: Which::ALL.get((number >> 8) as usize).copied().unwrap_or(Which::Gui), at: number as u8 }
    }

    pub fn give(self, values: &mut dyn Values) -> Result<Value, Fault> {
        values.new_handle(Thing::Source.id(), (self.of as u32) << 8 | u32::from(self.at)).map(Value::from)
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

impl How {
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Press => b"press",
            Self::Release => b"release",
            Self::Short => b"short",
            Self::Long => b"long",
            Self::Repeat => b"repeat",
        }
    }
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

/// A call of the script that has no answer yet. It may need room first, and that takes steps.
#[derive(Clone, Copy)]
pub(super) struct Asked {
    id: CallId,
    class: ClassId,
    item: u8,
    done: u8,
}

/// What came of a turn.
pub enum Step {
    /// There is more to do at once.
    Busy,
    /// Nothing goes on until the person does something, or until this time.
    Rest(Option<u64>),
    /// It needs what is in [`Life::wants`].
    Wants,
    /// A module has something to do, which can take long.
    Device(Which, bool),
    /// It waits for a line, and there is none.
    Line,
    /// It is over, and this is what stopped it.
    Over(Option<Fault>),
}

/// What is known of a script besides its texts, and nothing of this at its start.
#[derive(Default)]
pub struct Now {
    /// It is lines that the person types, one after the other.
    pub is_try: bool,
    /// Nobody is asked whether it fits.
    pub is_sure: bool,
    /// The person stopped the last one, so what that one waits for never comes.
    pub is_given_up: bool,
    /// The next run looks for room, and does not have to be asked for it again.
    is_looking: bool,
    /// It found too little, and goes on once there is [more](Life::gives_way).
    pub lacks_room: bool,
    /// How often something gave way for that since the script last got somewhere.
    gave_way: u8,
    /// It came to its end, and what it began last is still to be heard.
    is_done: bool,
    /// The first line of its file ran.
    has_begun: bool,
    /// How many runs come back at rest until the host heard of everything that the script does not reach any more.
    tidies: u8,
    pub read: Read,
    /// It ended, and this says whether something was wrong. What is left to do is to end what it began with the device.
    pub has_failed: Option<bool>,
    /// What the page of the script said that it does, before the person said yes.
    pub said: Uses,
    /// What there is memory for.
    pub has: Uses,
    /// What it did not say, and the script wanted.
    pub unsaid: Option<Use>,
    /// The line of its own file that it stood at when nobody ran it any more.
    pub stands: u32,
    /// How many of the [acts](Life::acts) the script was told of.
    heard: u32,
    /// Milliseconds that it was not paused, up to this turn.
    pub time: u64,
    pub wants: Option<Wants>,
    pub(super) asked: Option<Asked>,
    /// The module that a call of `require` gets once its code is here.
    pub(super) required: Option<Which>,
    /// The values of the modules by their names, and those of the files that were loaded by their paths.
    pub(super) loaded: Option<Kept>,
}

impl Now {
    /// Whether there is so much room. If not, the next run looks for it, and if it found none, something else has to go.
    fn has_room(&mut self, script: &mut dyn ScriptDoor, (bytes, values): (usize, usize)) -> bool {
        let has_room = script.room_for(bytes, values);
        (self.is_looking, self.lacks_room) = (has_room == Ok(false), has_room.is_err());
        has_room == Ok(true)
    }
}

#[derive(Default)]
pub struct Life {
    pub now: Now,
    pub path: Line,
    /// The file that it loads, or the line of "Try code" that runs.
    pub file: Line,
    /// What was typed or picked last.
    typed: Line,
    /// Why the person is asked whether it runs anyway.
    pub fits: Option<Fits>,
    /// What the person did.
    acts: Said,
    pub(super) calls: Calls,
    pub devices: Devices,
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

/// The whole path of a file that a script names from where it is, in what it calls a function with.
pub fn path(values: &dyn Values, script: &str) -> Result<Line, Fault> {
    let name: Text = values.argument(0)?;
    let name = utf8(values.text(name));
    let mut path = Line::default();
    if !name.starts_with('/') {
        path.push_all(apart(script).map_or("", |apart| apart.0));
        path.push('/');
    }
    path.push_all(name.strip_prefix("./").unwrap_or(name));
    if Where::new(path.as_str().as_bytes()).is_ok_and(|place| place.is_secret()) {
        return Err(Refusal::Unopened.fault());
    }
    Ok(path)
}

impl Life {
    /// It is of this script from now on, and has nothing of the one before: the one with this path, or lines that are typed
    /// when there is none. Each thing begins where it is, because all of them are more than the stack has room for.
    pub fn begin(&mut self, path: &str, said: Uses) {
        let is_try = path.is_empty();
        let wants = Some(if is_try { Wants::Console } else { Wants::Script });
        self.now = Now { is_try, is_sure: is_try, said, wants, read: Read::Due, ..Now::default() };
        self.path = Line::of(path);
        (self.fits, self.acts) = (None, Said::default());
        self.calls = Calls::default();
        self.devices.begin(path);
    }

    /// Takes the script up, with the file that was read for it.
    pub fn takes_up(&mut self, script: &mut dyn ScriptDoor, kit: &Kit) -> Result<(), Fault> {
        if let (None, Some(asks)) = (&self.now.loaded, kit.asks) {
            (asks.furnishes)(self, script)?;
        }
        // What the last line waits for is an error there.
        if core::mem::take(&mut self.now.is_given_up)
            && let Some(one) = self.takes_wait(&|wait| wait != Wait::Line)
        {
            script.fail(one, Refusal::Stopped.fault());
        }
        match core::mem::take(&mut self.now.read) {
            Read::Done => self.goes_on(script, true)?,
            Read::Unopened => self.goes_on(script, false)?,
            Read::NoRoom => {
                // Nor does anything wait for it.
                (self.now.wants, self.now.asked) = (None, None);
                _ = self.devices.gives_up();
                return Err(Fault::Memory);
            }
            Read::Later | Read::Due => {}
        }
        Ok(())
    }

    /// The file that it wanted was read, or is not there. The script goes on with that.
    fn goes_on(&mut self, script: &mut dyn ScriptDoor, is_there: bool) -> Result<(), Fault> {
        let of = match self.now.wants.take() {
            None => return Ok(()),
            Some(Wants::Extra(extra)) => {
                is_not_whole(script, extra.module());
                return Ok(());
            }
            Some(Wants::File { call, path, .. }) if !is_there => {
                if let Some(values) = script.values() {
                    path.into_iter().for_each(|path| values.release(path));
                    values.blame(self.file.as_str());
                }
                script.fail(call, Refusal::Unopened.fault());
                return Ok(());
            }
            Some(Wants::File { call, path, .. }) => Opened::File(call, path),
            Some(Wants::Line(call)) => Opened::File(call, None),
            Some(Wants::Script | Wants::Console) => Opened::Main,
            part @ Some(Wants::Part(_)) => {
                self.now.wants = part;
                return Ok(());
            }
        };
        let id = script.start();
        self.calls.push(id, of)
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
                (self.now.wants, self.now.is_looking) = (Some(Wants::Part(part)), true);
                return Ok(());
            }
            Err(_) => {
                (self.now.wants, self.now.lacks_room) = (Some(Wants::Part(part)), true);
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

    /// What the last call waits for that is not done by a module.
    pub fn wait(&self) -> Option<Wait> {
        self.calls.all.iter().rev().flatten().find_map(|open| match open.of {
            Opened::Waits(wait) => Some(wait),
            _ => None,
        })
    }

    fn takes_wait(&mut self, is_it: &dyn Fn(Wait) -> bool) -> Option<CallId> {
        self.calls.take(&|open| matches!(open.of, Opened::Waits(wait) if is_it(wait))).map(|open| open.id)
    }

    /// Runs this line next, if it waits for one.
    pub fn takes_line(&mut self, line: &Line) {
        if let Some(call) = self.takes_wait(&|wait| wait == Wait::Line) {
            self.file = line.clone();
            self.now.wants = Some(Wants::Line(call));
        }
    }

    /// The person did something. The script hears of it as soon as it stands still.
    pub fn hear(&mut self, act: Act, typed: &Line) {
        if act == Act::Before {
            _ = self.devices.events().push(Source::BEFORE, What::Nothing);
            return;
        }
        if matches!(act, Act::Typed | Act::Picked(true)) {
            self.typed = typed.clone();
        }
        // Nobody does more between two steps of a script than there is room for.
        self.acts.push(act);
    }

    #[inline(never)]
    pub fn step(&mut self, script: &mut dyn ScriptDoor, reach: &mut Reach<'_, '_>) -> Step {
        let due = self.devices.passes(self.now.time, reach.kit, reach.ports);
        let step = if self.now.is_done { Step::Over(None) } else { self.moves(script, reach) };
        match step {
            Step::Rest(next) => Step::Rest(sooner(next, due)),
            Step::Over(None) | Step::Line => {
                self.now.is_done = matches!(step, Step::Over(_));
                // A signal in its last line is heard like any other.
                self.devices.stays(self.now.time, reach.kit).map_or(step, |end| Step::Rest(Some(due.unwrap_or(end))))
            }
            step => step,
        }
    }

    fn moves(&mut self, script: &mut dyn ScriptDoor, reach: &mut Reach<'_, '_>) -> Step {
        if let Some(which) = self.devices.leaves(reach.kit) {
            return Step::Device(which, false);
        }
        let is_at_rest = script.values().is_some();
        if let Some((which, needs)) = self.devices.needs(reach.kit, script.values().map(|values| &*values))
            && is_at_rest
            && self.now.has_room(script, needs.room)
        {
            return Step::Device(which, needs.is_long);
        }
        if self.now.lacks_room {
            return Step::Wants;
        }
        let is_ready = match &self.now.wants {
            None => false,
            Some(Wants::Part(_)) => !core::mem::take(&mut self.now.is_looking) && is_at_rest,
            Some(_) => script.ready_to_read(),
        };
        if is_ready {
            return Step::Wants;
        }
        let is_looking = core::mem::take(&mut self.now.is_looking) || self.now.tidies > 0;
        let has_turn = self.now.wants.is_none() && !is_looking && is_at_rest;
        let result = if has_turn && let Some(asked) = self.now.asked {
            self.goes_on_with_call(script, reach, asked).map(|()| Step::Busy)
        } else if has_turn && self.acts.has_more(self.now.heard) {
            self.hears(script, reach.kit).map(|()| Step::Busy)
        } else {
            self.runs(script, reach)
        };
        result.unwrap_or_else(|fault| {
            script.end(fault);
            Step::Busy
        })
    }

    fn runs(&mut self, script: &mut dyn ScriptDoor, reach: &mut Reach<'_, '_>) -> Result<Step, Fault> {
        let event = script.run(SLICE);
        self.now.has_begun |= matches!(event, Event::Call(..) | Event::Returned(..) | Event::Idle);
        if matches!(event, Event::Call(..) | Event::Returned(..)) {
            self.now.gave_way = 0;
        }
        match event {
            Event::Paused { at_rest } => self.now.tidies = self.now.tidies.saturating_sub(at_rest.into()),
            Event::Call(id, class, item) => self.now.asked = Some(Asked { id, class, item, done: 0 }),
            Event::Dropped(class, number) => {
                self.devices.gone(script.values().ok_or(Fault::Busy)?, class, number);
            }
            Event::Returned(id, value) => return self.returned(script, id, value),
            Event::Left(id) => {
                self.now.asked.take_if(|asked| asked.id == id);
                self.devices.left(id);
                if let Some(Open { of: Opened::File(_, Some(path)), .. }) = self.calls.take(&|open| open.id == id)
                    && let Some(values) = script.values()
                {
                    values.release(path);
                }
            }
            Event::Needs(part) => self.now.wants = Some(Wants::Part(part)),
            Event::NeedsCode(code) => self.now.wants = Some(Wants::Extra(Extra::Code(code))),
            Event::NeedsRoom => self.now.lacks_room = true,
            Event::Failed(why) => return Ok(Step::Over(Some(why))),
            Event::Idle if self.now.tidies > 0 => self.now.tidies -= 1,
            // It looked for room, and somebody else has to do something now.
            Event::Idle
                if self.now.asked.is_some()
                    || self.now.wants.is_some()
                    || self.devices.leaves(reach.kit).is_some()
                    || self.devices.needs(reach.kit, None).is_some() => {}
            Event::Idle => return self.rest(script, reach.kit),
        }
        Ok(Step::Busy)
    }

    /// Whether this can go for more room.
    pub fn gives_way(&self, extra: Extra) -> bool {
        const MOST: u8 = 2 * Room::MOST as u8;
        self.now.gave_way < MOST && self.can_go(extra)
    }

    /// Whether what the script does right now needs this, so that it would only come back.
    pub fn is_in_use(&self, extra: Extra) -> bool {
        let asked = self.now.asked.and_then(|asked| Which::of(asked.class)).map(|(which, _)| which);
        match extra {
            Extra::Code(_) => true,
            Extra::Device(which) => asked == Some(which) || self.devices.owner() == Some(which),
            _ => false,
        }
    }

    /// Something went, or nothing can.
    pub fn has_way(&mut self, is_more: bool) {
        self.now.lacks_room = false;
        if is_more {
            self.now.gave_way += 1;
        } else {
            self.now.read = Read::NoRoom;
        }
    }

    /// Whether another one can have the place of this while the script goes on. The device has it there again in a few
    /// hundredths of a second.
    pub fn can_go(&self, extra: Extra) -> bool {
        match extra {
            // A call of `math` asked for it, and needs the two together.
            Extra::Code(Code::Curves) => self.now.asked.is_none(),
            // So does a call of its own, until it is known which module comes.
            Extra::Asks => {
                self.now.required.is_some() || self.now.asked.is_none_or(|one| Which::of(one.class).is_some())
            }
            Extra::Code(_) | Extra::Folders => true,
            Extra::Device(which) => self.devices.is_idle(which),
            Extra::Chore(_) => false,
        }
    }

    /// Whether the code of this module is here. If not, it is what is wanted next, and then the same is asked again.
    pub fn has(&mut self, which: Which, kit: &Kit) -> bool {
        let is_here = kit.has(which);
        if !is_here && self.now.wants.is_none() {
            self.now.wants = Some(Wants::Extra(Extra::Device(which)));
        }
        is_here
    }

    /// What went wrong, as the person reads it.
    pub fn wrong(&self, script: &mut dyn ScriptDoor, why: Fault, has_printed: bool) -> Wrong {
        let mut about = cut(script.subject());
        if let (Some(thrown), Some(values)) = (script.thrown(), script.values()) {
            about = oxiflipper_design::Text::default();
            // What has no text has only the sentence that something was thrown.
            _ = values.show(thrown, &mut |bytes| letters(bytes).for_each(|letter| _ = about.push(letter)));
        }
        let room = script.values().map_or(0, |values| values.room() as u32);
        let (line, is_early) = (self.line(script), !self.now.has_begun && is_of_the_file(why));
        let mut wrong = Wrong { about, line, is_early, room, has_printed, ..Wrong::of(why) };
        for (at, spot) in core::iter::once(&mut wrong.at).chain(&mut wrong.callers).enumerate() {
            let Some(place) = script.place(at) else { break };
            *spot = Spot { line: place.line, file: oxiflipper_design::Text::of(name_of(utf8(place.file))) };
        }
        wrong
    }

    /// The line of its own file that runs, or that called what does.
    pub fn line(&self, script: &dyn ScriptDoor) -> u32 {
        // Further up than this nobody finds the way.
        let mut places = (0..64).map_while(|at| script.place(at));
        places.find(|place| place.file == self.path.as_str().as_bytes()).map_or(0, |place| place.line)
    }

    fn returned(&mut self, script: &mut dyn ScriptDoor, id: CallId, value: Value) -> Result<Step, Fault> {
        let Some(open) = self.calls.take(&|open| open.id == id) else { return Ok(Step::Busy) };
        let values = script.values().ok_or(Fault::Busy)?;
        match open.of {
            Opened::Callback(number) => self.devices.events().returned(values, number, value)?,
            Opened::File(call, path) => {
                if let Some(path) = path {
                    self.keeps_file(values, path, value)?;
                }
                script.answer(call, value);
            }
            Opened::Main if self.now.is_try => {
                let Some(console) = values.read_as::<Function>(value) else { return Ok(Step::Over(None)) };
                let id = script.call(console, Value::UNDEFINED, &[Thing::Prompt.id().into()])?;
                self.calls.push(id, Opened::Main)?;
            }
            // What its promises still do comes first, and then nothing runs.
            Opened::Main | Opened::Waits(_) => {}
        }
        Ok(Step::Busy)
    }

    /// Nothing runs: the next thing that is due happens.
    fn rest(&mut self, script: &mut dyn ScriptDoor, kit: &Kit) -> Result<Step, Fault> {
        match self.wait() {
            // What a promise began with a device is still to come.
            _ if self.devices.is_busy() => return Ok(Step::Rest(None)),
            None => return Ok(Step::Over(None)),
            Some(Wait::Until(time)) if self.now.time < time => return Ok(Step::Rest(Some(time))),
            Some(Wait::Until(_)) => self.answers(script),
            Some(Wait::Line) => return Ok(Step::Line),
            Some(Wait::Fits) => return Ok(Step::Rest(None)),
            Some(Wait::Loop) if self.has(Which::EventLoop, kit) && self.now.has_room(script, ROOM) => {
                match self.devices.get(Which::EventLoop, kit)?.idle(script, self.now.time, &self.typed)? {
                    Idle::Called(id, number) => self.calls.push(id, Opened::Callback(number))?,
                    Idle::Again => {}
                    Idle::Looks => self.now.is_looking = true,
                    Idle::Over => self.answers(script),
                    Idle::Rest(next) => return Ok(Step::Rest(next)),
                }
            }
            Some(Wait::Loop) => {}
        }
        Ok(Step::Busy)
    }

    /// What the last function waited for is there.
    fn answers(&mut self, script: &mut dyn ScriptDoor) {
        if let Some(call) = self.takes_wait(&|_| true) {
            script.answer(call, Value::UNDEFINED);
        }
    }

    /// Tells the script of the next thing that the person did.
    fn hears(&mut self, script: &mut dyn ScriptDoor, kit: &Kit) -> Result<(), Fault> {
        let values = script.values().ok_or(Fault::Busy)?;
        let gui = self.devices.screens();
        let rows = gui.seen().map_or(0, |(at, _)| gui.count(values, at));
        if !self.now.has_room(script, (ROOM.0 + 16 * rows, ROOM.1)) {
            return Ok(());
        }
        if self.devices.hearer().is_some_and(|which| !self.has(which, kit)) {
            return Ok(());
        }
        let Some(act) = self.acts.next(&mut self.now.heard) else { return Ok(()) };
        if act == Act::Anyway {
            if self.wait() == Some(Wait::Fits) {
                self.answers(script);
            }
            return Ok(());
        }
        let values = script.values().ok_or(Fault::Busy)?;
        if let Some((call, answer)) = self.devices.acts(values, act, self.typed.as_str(), kit)? {
            script.answer(call, answer);
        }
        Ok(())
    }

    // What the script calls.

    fn goes_on_with_call(
        &mut self,
        script: &mut dyn ScriptDoor,
        reach: &mut Reach<'_, '_>,
        asked: Asked,
    ) -> Result<(), Fault> {
        let Asked { id, class, item, done } = asked;
        let call = host::call(class, item);
        let of = Which::of(class);
        if let Some((which, _)) = of
            && !self.has(which, reach.kit)
        {
            return Ok(());
        }
        let called = Called {
            class: of.map_or(0, |(_, class)| class),
            item,
            done: done.into(),
            now: self.now.time,
            script: self.path.as_str(),
            kit: reach.kit,
            is_full: self.devices.events().is_full(),
        };
        let values = script.values().ok_or(Fault::Busy)?;
        let room = match (of, call) {
            (Some((which, _)), _) => self.devices.get(which, reach.kit)?.room(values, &called),
            // The engine has room for so little at every call.
            (_, Some(Call::Print | Call::Warn | Call::Log | Call::Delay)) => (0, 0),
            _ => ROOM,
        };
        if !self.now.has_room(script, room) {
            return Ok(());
        }
        let values = script.values().ok_or(Fault::Busy)?;
        let result = match (of, call) {
            (Some((which, class)), _) => {
                let does = self.devices.get(which, reach.kit)?.wants(class, item);
                match is_said(&mut self.now, values, does, which.name()) {
                    Ok(()) => self.devices.call(which, id, values, &called, reach.ports),
                    Err(fault) => Err(fault),
                }
            }
            (None, Some(call)) => self.call(values, call, id, reach),
            (None, None) => return Err(Refusal::Later.fault()),
        };
        self.now.asked = None;
        match result {
            Ok(Reply::Value(value)) => _ = script.answer(id, value),
            Ok(Reply::Later) => {}
            Ok(Reply::Waits(wait)) => match self.calls.push(id, Opened::Waits(wait)) {
                Ok(()) if wait == Wait::Loop => _ = script.park(id),
                Ok(()) => {}
                Err(fault) => _ = script.fail(id, fault),
            },
            Ok(again) => {
                self.now.asked = Some(Asked { done: done.saturating_add(1), ..asked });
                match again {
                    Reply::Needs(extra) => self.now.wants = Some(Wants::Extra(extra)),
                    Reply::Tidies => {
                        script.collect();
                        // One that finds it, and one after the last that the host hears of.
                        self.now.tidies = 2;
                    }
                    _ => {}
                }
            }
            // A script that goes on where the person did not say yes could try it again and again.
            Err(fault) if self.now.unsaid.is_some() => script.end(fault),
            Err(fault) => _ = script.fail(id, fault),
        }
        Ok(())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        call: Call,
        id: CallId,
        reach: &mut Reach<'_, '_>,
    ) -> Result<Reply, Fault> {
        let printed = &mut *reach.printed;
        let value = match call {
            Call::Log => Value::UNDEFINED,
            Call::Print | Call::Warn | Call::WrongLine => {
                printed.new_line(if call == Call::Print { "" } else { "! " });
                let mut at = 0;
                while let Some(value) = values.given(at) {
                    printed.write(if at == 0 { b"" } else { b" " });
                    values.show(value, &mut |bytes| printed.write(bytes))?;
                    at += 1;
                }
                Value::UNDEFINED
            }
            Call::NextLine => return Ok(Reply::Waits(Wait::Line)),
            Call::Delay => {
                let time: u32 = values.argument(0)?;
                return Ok(Reply::Waits(Wait::Until(self.now.time + u64::from(time))));
            }
            Call::Require if let Some(which) = self.now.required => {
                if !reach.kit.has(which) {
                    return Ok(Reply::Needs(Extra::Device(which)));
                }
                self.now.required = None;
                self.gives(values, which, reach.kit)?
            }
            Call::SaidLine | Call::Load | Call::Require | Call::Fits(_) => {
                let Some(asks) = reach.kit.asks else { return Ok(Reply::Needs(Extra::Asks)) };
                return (asks.does)(self, values, call, id, reach);
            }
        };
        Ok(Reply::Value(value))
    }

    /// Gives this module for the name in the call, and keeps it for the next time.
    #[inline(never)]
    fn gives(&mut self, values: &mut dyn Values, which: Which, kit: &Kit) -> Result<Value, Fault> {
        let name: Text = values.argument(0)?;
        let name: Short = cut(values.text(name));
        let name = plain(name.as_str());
        let of_screens = name.strip_prefix("gui/").unwrap_or_default();
        let module = self.devices.module(which, of_screens, kit, values).inspect_err(|_| values.blame(name))?;
        self.keeps(values, name, module)?;
        Ok(module)
    }

    /// Keeps what came of a file for the next time that it is loaded.
    #[inline(never)]
    fn keeps_file(&self, values: &mut dyn Values, path: Kept, value: Value) -> Result<(), Fault> {
        let name = values.read_as::<Text>(values.kept(&path));
        let name: Line = name.map_or_else(Line::default, |name| cut(values.text(name)));
        values.release(path);
        self.keeps(values, name.as_str(), value)
    }

    pub(super) fn keeps(&self, values: &mut dyn Values, name: &str, value: Value) -> Result<(), Fault> {
        let loaded = self.now.loaded.as_ref().and_then(|kept| values.read_as::<Object>(values.kept(kept)));
        loaded.map_or(Ok(()), |loaded| values.set(loaded, name, value))
    }
}

/// Ends a script that is about to do what its page did not say before the person said yes.
pub(super) fn is_said(now: &mut Now, values: &mut dyn Values, does: Option<Use>, about: &str) -> Result<(), Fault> {
    let Some(one) = does.filter(|one| one.needs_yes() && !now.said.have(*one)) else { return Ok(()) };
    Err(unsaid(now, values, one, about))
}

/// Why it ends, and the page says it from then on.
pub(super) fn unsaid(now: &mut Now, values: &mut dyn Values, does: Use, about: &str) -> Fault {
    now.unsaid = Some(does);
    refuse(values, Refusal::Unsaid, about)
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
