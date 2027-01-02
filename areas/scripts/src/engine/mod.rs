// SPDX-License-Identifier: GPL-3.0-only

//! Does what the area wants done with a script: runs one, and tells what comes of it. What only looks at the card is a
//! [work of its own](crate::looks), and not in here.
//!
//! ```text
//! Work --> Engine --> Life (what a script asked for, and its screens)
//!            |          |
//!          Ports     Machine (its memory, and the engine)
//! ```
//!
//! - **It outlives the area.** A job ends when the person pauses a script, and the script stays in here. The next job that
//!   says so goes on where it was.
//! - **A job can be told to stop at any point.** What it waits for fails then, and nothing is kept of that: what a script
//!   waits for is in its [`Life`], and never in the job.
//! - **It is plain code.** It waits [where it stands](oxiflipper_ports::Here), on a stack that whoever runs it has for it.
//! - **A paused script gives its memory back** when something else needs it: [`Engine::put_away`]. It comes back by itself
//!   when the person goes on with it.
//! - **It does nothing outside without a yes.** A module that sends, types or drives a pin acts with the
//!   [permit](Drivers::permit) of the run, and a script whose page did not say so before the person started it ends.

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_app::Tell;
use oxiflipper_ports::{Battery, Clock, Files, Images, Missed, Person, PlainFiles, Random, Stand, Stop, Stopped};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{Classes, Device, Event, Fault, FileDoor, Language, PAGE, Reading, ScriptDoor, Values};
use oxiflipper_storage::File;
use oxiflipper_ui::{CardTrouble, Ending};

use oxiflipper_design::Line;

use crate::work::{Checked, END, Found, Run, Screen, Short, Uses, Work};
use away::Away;
use card::problem;
use devices::{Kit, sooner};
use lends::LENDS;
use life::{Life, Reach, Read, SLICE, Step, Wait, Wants};
use texts::Printed;

mod acts;
mod asks;
mod away;
mod badusb;
mod blebeacon;
mod card;
mod checks;
mod chores;
mod console;
mod devices;
mod drawing;
mod event_loop;
mod flipper;
mod gpio;
mod gui;
mod host;
mod i2c;
mod kinds;
mod lends;
mod life;
mod machine;
mod math;
mod paths;
mod pictures;
mod question;
mod room;
mod screens;
mod serial;
mod signals;
mod standing;
mod storage;
mod store;
mod subghz;
mod texts;
mod things;
mod usbdisk;
mod views;

pub use asks::{ASKS, Asks};
pub(crate) use card::{Halt, Says, on_card};
pub use chores::{Chore, Does};
pub use console::{Console, Say};
pub use devices::{Drivers, Kit as Modules, Lent, Module, Stored, Typing, Which, Wired};
pub use machine::{AtHand, CanGo, Chores, Extra, Library, Machine, Reads, Runs, Shelf};
pub use paths::{PATHS, Paths};
pub use room::Room;
pub use standing::{Paused, Standing};
pub use storage::{Folders, folders};
pub(crate) use texts::{BACK, Long, apart, cut, part, tell_part};

/// What the jobs ask of the device.
pub struct Ports<'p> {
    pub files: Files<'p>,
    /// Nobody else has it while a job of a script runs. None for one that did not [say](Uses::opens_image) that it opens one.
    pub images: Option<&'p dyn Images>,
    pub clock: &'p dyn Clock,
    /// They are [`PATHS`].
    pub paths: &'p dyn Paths,
    pub battery: &'p dyn Battery,
    pub random: &'p dyn Random,
    /// The light, the vibration and the speaker.
    pub person: &'p dyn Person,
    /// What the person calls the device.
    pub name: &'p str,
    pub language: oxiflipper_ui::Language,
    /// Where a command line reads what the script prints that it started.
    pub console: Option<&'p Console>,
    pub standing: &'p mut Standing,
    /// Where the engine stands, and what tells the job to stop.
    pub here: Stand<'p>,
    pub drivers: Drivers<'p>,
}

impl Ports<'_> {
    /// The files, for what waits where the engine stands.
    pub const fn card(&mut self) -> PlainFiles<'_> {
        self.files.at(self.here)
    }
}

/// How often what a script prints is told, and how often a screen of it is. In milliseconds.
const PRINTS: u64 = 100;
const CHANGES: u64 = 50;

/// How long the code for a screen that is not there can wait for a script that is busy.
const LATE: u64 = 200;

/// How often it looks whether a command line has room for more.
const READS: u64 = 5;

/// Reading a file that takes longer than this says how far it is.
const PATIENCE: u64 = 300;

/// Whoever runs scripts has one of these, for as long as the device is on.
pub struct Engine<M> {
    machine: M,
    classes: Classes,
    /// What it is of, when one is there. The place stays, because it is more than the stack has room for.
    life: Life,
    has_life: bool,
    /// Where the block of the script is while something else has its memory.
    away: Option<Away>,
    printed: Printed,
    /// The [`Run::turn`] that the script is in, and how much of what the person did in it was heard.
    turn: u32,
    heard: u32,
}

/// What the area has of a script, since this job began.
#[derive(Default)]
struct Seen {
    view: Option<u32>,
    changes: Option<u32>,
    printed: usize,
    /// The byte or the row from which on it wants to have something, and the one that it has.
    look: u32,
    told: Option<u32>,
    /// When something was told last, and when the job began.
    at: Option<u64>,
    began: u64,
    hears_back: bool,
    is_waiting: bool,
}

/// What the script is told to do.
#[derive(Clone, Copy)]
enum Goes<'g> {
    Run(&'g Run),
    /// To run this line, which may do that.
    Line(&'g Line, Uses),
}

/// Why the script does not have the engine any more.
enum Came {
    /// Something has to be read.
    Wants,
    /// It ran the line that was typed.
    Line,
    /// It is over, and this says whether something was wrong.
    Over(bool),
}

/// What the area asks for in the meantime: see [`Changes`](oxiflipper_app::Changes).
type Changes<'c> = &'c dyn Fn() -> Option<Work>;

/// One job of a script, while that has the engine.
struct Turn<'t, 'p> {
    life: &'t mut Life,
    printed: &'t mut Printed,
    ports: &'t mut Ports<'p>,
    says: Says<'t>,
    changes: Changes<'t>,
    /// A line of "Try code" that it did not run yet.
    line: Option<&'t Line>,
    /// How much of what the person did in this turn was heard.
    heard: &'t mut u32,
    seen: Seen,
    /// When the job began, by the clock of the device and by that of the script.
    began: u64,
    before: u64,
}

// A work that is large on the stack has its own function, so that the others do not have that on theirs.
impl<M: Machine> Engine<M> {
    /// The memory of a script comes from the machine, and chance and the time of day from the device.
    pub fn new(machine: M, device: &'static Device) -> Self {
        let classes = Classes::new(Which::CLASSES);
        classes.use_device(device);
        Self {
            machine,
            classes,
            life: Life::default(),
            has_life: false,
            away: None,
            printed: Printed::NOTHING,
            turn: 0,
            heard: 0,
        }
    }

    /// What those scripts need that use more than their screens, for the next job. See [`Devices::lend`].
    pub fn lend(&mut self, lent: Lent) {
        self.life.devices.lend(lent);
    }

    /// Whether there is no script, also none on the card, and no line of "Try code" that others can come after.
    pub fn is_empty(&self) -> bool {
        self.there().is_none()
    }

    /// Whether a script has memory that something else could have: see [`Engine::put_away`].
    pub fn holds(&self) -> bool {
        self.there().is_some() && self.away.is_none()
    }

    /// Gives the memory of the script back, while no job runs. One that is paused goes to the card, and comes back by itself.
    /// Without a card, or one with room, it stays where it is.
    pub fn put_away(&mut self, files: PlainFiles<'_>) -> Result<(), ProblemCode> {
        if self.holds() {
            self.away = Some(Away::put(&mut self.machine, files).map_err(|halt| match halt {
                Halt::Problem(code) => code,
                Halt::Stopped => ProblemCode::Busy,
            })?);
        }
        Ok(())
    }

    /// Does one work. `changes` gives the other values that it has in the meantime: see
    /// [`Changes`](oxiflipper_app::Changes).
    #[inline(never)]
    pub fn work(
        &mut self,
        work: &Work,
        ports: &mut Ports<'_>,
        changes: &dyn Fn() -> Option<Work>,
        tell: &Tell<'_, Found>,
    ) -> Ending {
        let says = Says { tell, here: ports.here };
        let ending = self.does(work, ports, changes, says).unwrap_or_else(Ending::from);
        ports.standing.paused = self.paused();
        ending
    }

    fn does(
        &mut self,
        work: &Work,
        ports: &mut Ports<'_>,
        changes: Changes<'_>,
        says: Says<'_>,
    ) -> Result<Ending, Halt> {
        match work {
            Work::Printed { from } => {
                tell_part(says, &self.printed, part(&self.printed, *from), self.printed.count())?;
            }
            Work::Check { path } => self.check(path, ports, says)?,
            Work::End => {
                if self.is_paused() {
                    let line = self.life.now.stands;
                    self.end(false, ports);
                    says.ends(line, self.printed.count() > 0)?;
                }
            }
            Work::Run(run) => {
                let console = ports.console;
                let done = self.run(run, ports, changes, says);
                self.rests(ports);
                if let Some(console) = console {
                    console.is_over(done.map_or_else(Ending::from, |()| Ending::Done));
                }
                done?;
            }
            Work::Try { line, uses, .. } => {
                let done = self.try_line(line, *uses, ports, says);
                self.rests(ports);
                done?;
            }
            // See `looks`.
            Work::List { .. } | Work::Read { .. } | Work::Find { .. } | Work::Copy { .. } | Work::Paths { .. } => {}
        }
        Ok(Ending::Done)
    }

    /// The script that was begun and did not end.
    fn is_paused(&self) -> bool {
        self.there().is_some_and(|life| !life.now.is_try)
    }

    fn paused(&self) -> Option<Paused> {
        let Life { path, devices, .. } = &self.life;
        self.is_paused().then(|| Paused { path: path.clone(), hears_back: devices.hears_back() })
    }

    /// Nothing else can be done as long as one is paused.
    #[inline(never)]
    fn tells_paused(&self, says: Says<'_>) -> Result<(), Halt> {
        Ok(self.paused().map_or(Ok(()), |paused| says.is_paused(paused))?)
    }

    /// What has the engine, and is not over.
    fn there(&self) -> Option<&Life> {
        Some(&self.life).filter(|life| self.has_life && life.now.has_failed.is_none())
    }

    /// What the job had besides the script is free for others.
    fn rests(&mut self, ports: &mut Ports<'_>) {
        if self.has_life {
            if self.life.devices.has_files_without(self.machine.kit()) {
                _ = self.machine.bring(ports.here.with(&Stop::new()), Extra::Device(Which::Storage), &|extra| {
                    self.life.can_go(extra)
                });
            }
            self.life.devices.rests(self.machine.kit(), ports);
        }
    }

    /// Lets go of the script, whatever it was doing, and ends what it began with the device.
    fn end(&mut self, has_failed: bool, ports: &mut Ports<'_>) {
        if self.has_life && self.life.devices.has_to_end() {
            // What does that went with the memory of the script. Without the card there is nothing to end either.
            _ = self.comes_back(ports).and_then(|()| self.brings(ports.here));
        }
        if core::mem::take(&mut self.has_life) {
            self.life.devices.rests(self.machine.kit(), ports);
            self.life.devices.ends(has_failed, self.machine.kit(), ports);
        }
        self.machine.free();
        if let Some(away) = self.away.take() {
            away.forget(ports.card());
        }
    }

    /// Another script in the place of the one that was there.
    fn begin(&mut self, path: &str, said: Uses, ports: &mut Ports<'_>) -> Result<(), Halt> {
        self.end(false, ports);
        self.printed.clear();
        self.life.begin(path, said);
        self.machine.begin(ports.here, self.life.language())?;
        self.has_life = true;
        Ok(())
    }

    /// Takes the memory of the script again, if something else had it.
    fn comes_back(&mut self, ports: &mut Ports<'_>) -> Result<(), Halt> {
        if let (Some(away), true) = (&self.away, self.has_life) {
            away.bring(&mut self.machine, ports.card())?;
        }
        if let Some(away) = self.away.take() {
            away.forget(ports.card());
        }
        Ok(())
    }

    /// Loads the modules that the script has, as far as they are not there.
    fn brings(&mut self, here: Stand<'_>) -> Result<(), Halt> {
        let Self { machine, life, has_life: true, .. } = self else { return Ok(()) };
        loop {
            let kit = machine.kit();
            let files = life.devices.has_files_without(kit).then_some(Which::Storage);
            let Some(which) = life.devices.lacks(kit).or(files) else { return Ok(()) };
            machine.bring(here, Extra::Device(which), &|extra| life.can_go(extra))?;
        }
    }

    /// Reads a script as code after somebody [looked](crate::looks) what it does, and runs nothing of it.
    #[inline(never)]
    fn check(&mut self, path: &Line, ports: &mut Ports<'_>, says: Says<'_>) -> Result<(), Halt> {
        let Some(uses) = ports.standing.checks.take().filter(|_| !self.is_paused()) else { return Ok(()) };
        let mut checked = Checked { uses, is_paused: false, is_read: true, line: 0, about: Short::default() };
        // The lines of "Try code" that were there go.
        self.begin(path.as_str(), uses, ports)?;
        let Self { machine, classes, life, has_life: true, .. } = self else { return Ok(()) };
        let mut look = |script: &mut dyn ScriptDoor, _: &mut dyn Library, _: &Kit| {
            // What is wrong with a file comes when it is started. Whatever else it does then goes no further than its own
            // memory, because nobody answers its calls.
            script.start();
            let event = (0..8).map(|_| script.run(1)).find(|event| !matches!(event, Event::Paused { .. }));
            if matches!(event, Some(Event::Failed(why)) if life::is_of_the_file(why)) {
                checked.line = script.place(0).map_or(0, |place| place.line);
                checked.about = cut(script.subject());
            }
        };
        let here = says.here;
        let done = read_file(machine, life, ports, says).and_then(|_| Ok(machine.run(here, classes, &mut look)?));
        self.end(false, ports);
        done?;
        Ok(says.fact(Found::Checked(checked))?)
    }

    #[inline(never)]
    fn run(&mut self, run: &Run, ports: &mut Ports<'_>, changes: Changes<'_>, says: Says<'_>) -> Result<(), Halt> {
        // The same turn again is the same run, which something came in between of.
        let is_another = run.is_new && run.turn != self.turn;
        if self.is_paused() && (is_another || self.life.path != run.path) {
            return self.tells_paused(says);
        }
        if !self.is_paused() {
            if !run.is_new {
                return Err(ProblemCode::NotFound.into());
            }
            self.begin(run.path.as_str(), run.uses, ports)?;
        }
        if run.turn != self.turn {
            (self.turn, self.heard) = (run.turn, 0);
        }
        self.goes_on(Goes::Run(run), ports, changes, says)
    }

    #[inline(never)]
    fn try_line(&mut self, line: &Line, uses: Uses, ports: &mut Ports<'_>, says: Says<'_>) -> Result<(), Halt> {
        if self.is_paused() {
            return self.tells_paused(says);
        }
        // One that was stopped while it was busy does not hear of another line.
        if self.there().is_none_or(|life| life.wait().is_none() && life.now.wants.is_none()) {
            self.begin("", uses, ports)?;
        }
        self.goes_on(Goes::Line(line, uses), ports, &|| None, says)
    }

    /// Runs what is there until it ends or has to stop.
    fn goes_on(
        &mut self,
        goes: Goes<'_>,
        ports: &mut Ports<'_>,
        changes: Changes<'_>,
        says: Says<'_>,
    ) -> Result<(), Halt> {
        if let Err(halt) = self.comes_back(ports) {
            // Without the card it can come back later, and in any other case it is over.
            if matches!(halt, Halt::Problem(code) if CardTrouble::of(code).is_none()) {
                self.end(true, ports);
            }
            return Err(halt);
        }
        let Self { machine, classes, life, has_life: true, printed, heard, .. } = self else {
            return Err(ProblemCode::Failed.into());
        };
        let began = ports.clock.now();
        let (is_sure, uses, look, line) = match goes {
            Goes::Run(run) => (run.is_sure, run.uses, run.look, None),
            Goes::Line(line, uses) => (true, uses, END, Some(line)),
        };
        life.now.is_sure |= is_sure;
        (life.now.said, life.now.has) = (uses, ports.standing.uses);
        life.now.is_given_up |= life.now.is_try && life.now.wants.is_none();
        let (before, seen) = (life.now.time, Seen { look, began, ..Seen::default() });
        let mut turn = Turn { life, printed, ports, says, changes, line, heard, seen, began, before };
        if let Goes::Run(run) = goes {
            turn.hears_of(run);
        }
        let over = loop {
            match turn.fetches(machine) {
                // Nothing of it ran yet, so there is nothing to go on with.
                Err(halt @ Halt::Problem(_)) if matches!(turn.life.now.wants, Some(Wants::Script)) => {
                    self.end(false, ports);
                    return Err(halt);
                }
                done => done?,
            }
            let mut came = None;
            machine.run(turn.says.here, classes, &mut |script, library, kit| {
                let goes = turn.goes(script, library, kit);
                if goes.is_err() {
                    (turn.life.now.stands, turn.life.now.time) = (turn.life.line(script), turn.now());
                }
                came = Some(goes);
            })?;
            match came.ok_or(Halt::Stopped)?? {
                Came::Wants => {}
                Came::Line => break None,
                Came::Over(wrong) => break Some(wrong),
            }
        };
        let Some(is_wrong) = over else {
            return Ok(tell_part(says, turn.printed, part(turn.printed, END), turn.printed.count())?);
        };
        let has_printed = turn.printed.count() > 0;
        life.teaches(ports.standing);
        self.end(is_wrong, ports);
        if !is_wrong {
            if let Some(console) = ports.console {
                console.is_done();
            }
            says.ends(0, has_printed)?;
        }
        Ok(())
    }
}

impl Seen {
    /// Tells that this is on the display now, or what the script printed. Another screen begins where that one does, and the
    /// area says it when it is somewhere else.
    #[inline(never)]
    fn tells_screen(
        &mut self,
        says: Says<'_>,
        screen: Option<&dyn devices::Device>,
        values: &dyn Values,
    ) -> Result<(), Stopped> {
        let shows = screen.and_then(|screen| screen.shows(values)).unwrap_or_else(crate::printed);
        if self.view.replace(shows.view).is_some_and(|view| view != shows.view) {
            let is_at_end = matches!(shows.what, Screen::Printed | Screen::Page { at_end: true, .. });
            self.look = if is_at_end { END } else { 0 };
        }
        says.told(&mut Some(Found::Shows(shows)))
    }
}

impl Turn<'_, '_> {
    /// Has what the script wants before it goes on.
    fn fetches(&mut self, machine: &mut impl Machine) -> Result<(), Halt> {
        if self.life.now.lacks_room {
            let life = &*self.life;
            // What is in use goes last. It comes back after the others, where it is no longer in the way of the script.
            let is_more = machine.lets_go(&|extra| life.gives_way(extra) && !life.is_in_use(extra))
                || machine.lets_go(&|extra| life.gives_way(extra));
            self.life.has_way(is_more);
            return Ok(());
        }
        loop {
            let extra = match self.life.now.wants {
                Some(Wants::Extra(extra)) => extra,
                _ => match self.life.devices.lacks(machine.kit()) {
                    Some(which) => Extra::Device(which),
                    None => break,
                },
            };
            if !self.brings(machine, extra)? {
                return Ok(());
            }
        }
        if self.life.now.read == Read::Due {
            // What is made of a file takes more than the file, and the rest comes back after it.
            while machine.lets_go(&|extra| self.life.can_go(extra)) {}
            let is_there = read_file(machine, self.life, self.ports, self.says)?;
            self.life.now.read = if is_there { Read::Done } else { Read::Unopened };
        }
        // Without it nothing of the script runs.
        if self.life.now.loaded.is_none() && !self.brings(machine, Extra::Asks)? && self.life.now.read != Read::NoRoom {
            self.life.now.wants = Some(Wants::Extra(Extra::Asks));
        }
        Ok(())
    }

    /// Has this code, or does what it is for, and says whether it was there. If not, the script hears of that.
    fn brings(&mut self, machine: &mut impl Machine, extra: Extra) -> Result<bool, Halt> {
        let (life, here) = (&mut *self.life, self.says.here);
        let mut done = Ok(());
        let brought = match extra {
            Extra::Chore(chore) => machine.does(here, chore, &mut |does, here| {
                done = life.devices.does_chore(does, self.ports, here);
            }),
            extra => machine.bring(here, extra, &|extra| life.can_go(extra)),
        };
        let trouble = brought.err().filter(|code| CardTrouble::of(*code).is_some());
        if (brought.is_ok() || trouble.is_some() && matches!(extra, Extra::Chore(_)))
            && life.now.wants.take_if(|wants| matches!(wants, Wants::Extra(_))).is_some()
        {
            // The job of a chore that was stopped is still there, and comes here again.
            life.now.read = Read::Later;
        }
        done?;
        match brought {
            Ok(()) => {}
            Err(code) if trouble.is_some() => return Err(code.into()),
            // It is the memory that is full.
            Err(ProblemCode::Full) => life.now.read = Read::NoRoom,
            Err(_) => life.now.read = Read::Unopened,
        }
        Ok(brought.is_ok())
    }

    /// The time of the script.
    fn now(&self) -> u64 {
        self.before + (self.ports.clock.now() - self.began)
    }

    /// Hears what the person did, and where they look.
    fn hears(&mut self) -> bool {
        let next = (self.changes)();
        let Some(Work::Run(next)) = &next else { return false };
        self.hears_of(next);
        true
    }

    fn hears_of(&mut self, run: &Run) {
        self.seen.look = run.look;
        while let Some(act) = run.said.next(self.heard) {
            self.life.hear(act, &run.typed);
        }
    }

    /// Stands still while a command line reads what was printed.
    fn waits_for_reader(&mut self) {
        let (clock, stop) = (self.ports.clock, self.says.here.stop());
        while !self.ports.console.is_none_or(|console| console.takes(self.printed)) && stop.is_wanted() {
            if self.rests(Some(clock.now() + READS), &mut |_, _| false).is_err() {
                return;
            }
        }
    }

    /// Waits until the job has to stop, the person did something, or it is this time.
    fn rests(
        &mut self,
        until: Option<u64>,
        hears: &mut dyn FnMut(&mut Self, &mut Context<'_>) -> bool,
    ) -> Result<(), Stopped> {
        let (clock, here) = (self.ports.clock, self.says.here);
        here.wait(poll_fn(|cx| {
            if !here.stop().is_wanted() || hears(self, cx) {
                return Poll::Ready(());
            }
            until.map_or(Poll::Pending, |until| clock.poll_until(cx, until))
        }))
    }

    /// Runs the script until it needs something that is not here, or is over.
    fn goes(&mut self, script: &mut dyn ScriptDoor, library: &mut dyn Library, kit: &Kit) -> Result<Came, Halt> {
        if let Err(fault) = self.life.takes_up(script, kit) {
            script.end(fault);
        }
        let here = self.says.here;
        loop {
            self.life.now.time = self.now();
            if !here.stop().is_wanted() {
                return Err(Halt::Stopped);
            }
            self.hears();
            let step = self.life.step(script, &mut Reach { printed: self.printed, ports: self.ports, kit });
            match step {
                Step::Over(why) => {
                    // Nobody has to hear it for that.
                    _ = self.tells_end(script, why);
                    return Ok(Came::Over(why.is_some()));
                }
                Step::Wants if self.life.now.lacks_room || !self.takes(script, library)? => {
                    // What comes may take the place of the code for the screen.
                    _ = self.tells(script, kit, true)?;
                    return Ok(Came::Wants);
                }
                Step::Line => {
                    let Some(line) = self.line.take() else { return Ok(Came::Line) };
                    self.printed.clear();
                    self.life.takes_line(line);
                }
                _ => {}
            }
            self.waits_for_reader();
            let is_busy = !matches!(step, Step::Rest(_) | Step::Device(_, true));
            let later = self.tells(script, kit, is_busy)?;
            let next = match step {
                Step::Rest(next) => next,
                // What the script said before that is on the display first.
                Step::Device(_, true) if later.is_some() => None,
                step => {
                    if let Step::Device(which, _) = step {
                        if let Some(extra) = self.life.devices.needs_code(kit) {
                            self.life.now.wants = Some(Wants::Extra(extra));
                            return Ok(Came::Wants);
                        }
                        self.life.devices.does(which, script, kit, self.ports)?;
                    }
                    here.breathe()?;
                    continue;
                }
            };
            let next = sooner(next.map(|next| self.began + next.saturating_sub(self.before)), later);
            self.rests(next, &mut |turn, cx| turn.hears() || turn.life.devices.hears(cx, kit, turn.ports))?;
        }
    }

    /// Has what the script wants, if it does not have to be put down for that.
    fn takes(&mut self, script: &mut dyn ScriptDoor, library: &mut dyn Library) -> Result<bool, Halt> {
        let Some(Wants::Part(part)) = self.life.now.wants else {
            self.life.now.read = Read::Due;
            return Ok(false);
        };
        self.life.now.wants = None;
        self.life
            .takes_part(script, library, self.says.here, part)
            .inspect_err(|_| self.life.now.wants = Some(Wants::Part(part)))?;
        Ok(true)
    }

    /// The last of what a line printed, all of it for who reads along, and why the script stopped while that is still there
    /// to say so.
    #[inline(never)]
    fn tells_end(&mut self, script: &mut dyn ScriptDoor, why: Option<Fault>) -> Result<(), Stopped> {
        if self.life.now.is_try {
            tell_part(self.says, self.printed, part(self.printed, END), self.printed.count())?;
        }
        self.waits_for_reader();
        why.map_or(Ok(()), |why| self.tells_wrong(script, why))
    }

    #[inline(never)]
    fn tells_wrong(&mut self, script: &mut dyn ScriptDoor, why: Fault) -> Result<(), Stopped> {
        let found = &mut Some(Found::Wrong(self.life.wrong(script, why, self.printed.count() > 0)));
        if let (Some(Found::Wrong(wrong)), Some(console)) = (&*found, self.ports.console) {
            console.is_wrong(wrong);
        }
        self.says.told(found)
    }

    /// Tells what the script asks the person, if it is not asked already.
    #[inline(never)]
    fn tells_question(&mut self) -> Result<(), Stopped> {
        let life = &self.life;
        let mut asks = match &life.fits {
            Some(fits) if life.wait() == Some(Wait::Fits) => Some(Found::DoesNotFit(fits.clone())),
            _ => life.devices.asks(),
        };
        let was_waiting = core::mem::replace(&mut self.seen.is_waiting, asks.is_some());
        if asks.is_none() || was_waiting { Ok(()) } else { self.says.told(&mut asks) }
    }

    /// Tells what the area does not have yet, and gives the time from which on there is more.
    #[inline(never)]
    fn tells(&mut self, script: &mut dyn ScriptDoor, kit: &Kit, is_busy: bool) -> Result<Option<u64>, Stopped> {
        self.tells_question()?;
        let Self { life, printed, says, seen, .. } = self;
        let now = self.ports.clock.now();
        if !seen.hears_back && life.devices.hears_back() {
            seen.hears_back = true;
            says.hears_back()?;
        }
        let screens = life.devices.screens();
        let (is_try, has_screen, changes) = (life.now.is_try, screens.seen().is_some(), screens.changes);
        let is_printed = is_try || !has_screen;
        let is_other = seen.changes != Some(changes);
        let looks_elsewhere = seen.told != Some(seen.look);
        if !is_other && !looks_elsewhere && !(is_printed && seen.printed != printed.count()) {
            return Ok(None);
        }
        // Where the person looks is there at once, and the rest as often as anybody can read it. What a script does in one go
        // comes together, if it does not take long.
        let next = seen.at.map_or(seen.began, |at| at + if is_printed { PRINTS } else { CHANGES });
        let next = if is_busy { next + CHANGES } else { next };
        let teller = screens.teller().filter(|_| !is_try);
        let is_last = life.now.wants.is_some() && teller.is_some_and(|which| kit.has(which));
        if now < next && !is_last && !(looks_elsewhere && seen.at.is_some()) {
            return Ok(Some(next));
        }
        if let Some(which) = teller.filter(|which| !kit.has(*which)) {
            // What the script does in one go comes before the code that says what it came to, and a call that waits for its own
            // code always does.
            let is_later = is_busy && now < next + LATE || life.now.asked.is_some() || script.values().is_none();
            return Ok(if is_later {
                Some((next + LATE).max(now))
            } else {
                _ = life.has(which, kit);
                Some(now)
            });
        }
        // In the middle of something nobody can look at its values. It is not there for long.
        let Some(values) = script.values() else { return Ok(Some(now)) };
        (seen.changes, seen.printed, seen.at) = (Some(changes), printed.count(), Some(now));
        let mut text = None;
        if !is_try {
            let screen = screens.teller().and_then(|which| life.devices.get(which, kit).ok());
            if is_other {
                seen.tells_screen(*says, screen.as_deref(), values)?;
            }
            if let Some(screen) = screen {
                text = screen.tells(values, seen.look, is_other, LENDS, &mut |found| says.told(found))?;
            }
        }
        seen.told = Some(seen.look);
        if is_printed {
            tell_part(*says, *printed, part(*printed, seen.look), printed.count())?;
        } else if let Some(text) = text {
            tell_part(*says, &text, part(&text, seen.look), text.len())?;
        }
        Ok(None)
    }
}

impl Life {
    /// Its page says more of this script the next time, if it wanted more than that had said.
    #[inline(never)]
    fn teaches(&self, standing: &mut Standing) {
        if let Some(one) = self.now.unsaid {
            standing.learns(&self.path, one);
        }
    }

    /// What its first file is written in, which says how large a reader it needs.
    fn language(&self) -> Language {
        // Who types a line can write the types of a value beside it.
        if self.now.is_try { Language::TypeScript } else { Language::of(self.path.as_str().as_bytes()) }
    }
}

/// The bytes of a file that is read as code.
enum Bytes<'f> {
    Card(PlainFiles<'f>, File),
    /// They are at hand.
    Text(&'f str),
}

impl Bytes<'_> {
    fn read(&mut self, at: u32, into: &mut [u8]) -> Result<usize, Halt> {
        match self {
            Self::Card(files, file) => Ok(files.read(file, at.into(), into)?),
            Self::Text(text) => {
                let rest = text.as_bytes().get(at as usize..).unwrap_or_default();
                into.iter_mut().zip(rest).for_each(|(place, byte)| *place = *byte);
                Ok(rest.len().min(into.len()))
            }
        }
    }
}

/// Reads the file that the script wants, and says whether it is there. A problem is one of the card itself, or of the script
/// that the person runs. That any other file is not there, the script hears.
fn read_file(machine: &mut impl Machine, life: &Life, ports: &mut Ports<'_>, says: Says<'_>) -> Result<bool, Halt> {
    let here = says.here;
    let (path, text, names) = match &life.now.wants {
        Some(Wants::File { names, .. }) => (life.file.as_str(), "", *names),
        Some(Wants::Console) => ("", host::CONSOLE, None),
        Some(Wants::Line(_)) => ("", life.file.as_str(), None),
        _ => (life.path.as_str(), "", None),
    };
    let (mut bytes, mut whole) = (Bytes::Text(text), 0);
    if !path.is_empty() {
        let files = ports.files.at(here);
        match on_card(path).map_err(Missed::from).and_then(|path| files.open(path)) {
            Ok(file) => {
                whole = file.size() as u32;
                bytes = Bytes::Card(files, file);
            }
            Err(Missed::Card(error))
                if matches!(life.now.wants, Some(Wants::File { .. })) && CardTrouble::of(problem(error)).is_none() =>
            {
                return Ok(false);
            }
            Err(missed) => return Err(missed.into()),
        }
    }
    let language = if path.is_empty() { Language::TypeScript } else { Language::of(path.as_bytes()) };
    let mut read = Err(Halt::Stopped);
    machine.read(here, path.as_bytes(), language, names, &mut |file| {
        read = feed(file, &mut bytes, whole, ports.clock, says);
    })?;
    read.map(|()| true)
}

/// Gives the reader all of a file with so many bytes. It reads it twice.
fn feed(
    file: &mut dyn FileDoor,
    bytes: &mut Bytes<'_>,
    whole: u32,
    clock: &dyn Clock,
    says: Says<'_>,
) -> Result<(), Halt> {
    let (here, began) = (says.here, clock.now());
    let (mut last, mut round) = (0, 0);
    while here.stop().is_wanted() {
        match file.read(SLICE) {
            Reading::Done => return Ok(()),
            Reading::Paused => here.breathe()?,
            Reading::Page(at) => {
                let mut page = [0; PAGE];
                let count = bytes.read(at, &mut page)?;
                file.give(page.get(..count).unwrap_or_default());
                round += u32::from(at == 0 && last > 0) * whole;
                last = last.max(at);
                if clock.now() >= began + PATIENCE {
                    says.tell.progress((round + at).min(2 * whole), 2 * whole);
                }
            }
        }
    }
    Err(Halt::Stopped)
}
