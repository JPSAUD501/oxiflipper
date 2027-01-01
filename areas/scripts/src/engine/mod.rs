// SPDX-License-Identifier: GPL-3.0-only

//! Does the [`Work`] of the area: reads the scripts of the card, runs one, and tells what comes of it.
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
use oxiflipper_design::{Frame, Line, Text};
use oxiflipper_ports::{Battery, Clock, Files, Images, Missed, Person, PlainFiles, Random, Stand, Stop, Stopped};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{Classes, Device, Event, Fault, FileDoor, Language, PAGE, Reading, ScriptDoor, Values};
use oxiflipper_storage::File;
use oxiflipper_ui::{CardTrouble, Ending};

use crate::work::{Checked, DOTS, END, Found, ROOM, ROWS, Refusal, Run, Short, Uses, Work};
use away::Away;
use card::{Halt, Says, on_card, problem};
use devices::Kit;
use life::{Life, Reach, Read, SLICE, Source, Step, Wait, Wants};
use texts::{Long, Printed, part, tell_part};

mod away;
mod badusb;
mod blebeacon;
mod card;
mod checks;
mod chores;
mod console;
mod devices;
mod drawing;
mod gpio;
mod gui;
mod host;
mod i2c;
mod life;
mod machine;
mod paths;
mod question;
mod serial;
mod signals;
mod storage;
mod store;
mod subghz;
mod texts;
mod things;
mod usbdisk;

pub(crate) use card::uses_of;
pub use chores::{Chore, Does};
pub use console::{Console, Say};
pub use devices::{Drivers, Kit as Modules, Module, Which};
pub use machine::{AtHand, Chores, Extra, Library, Machine, Reads, Runs, Shelf};
pub use paths::{PATHS, Paths};
pub use storage::{Folders, folders};

/// What the jobs ask of the device.
pub struct Ports<'p> {
    pub files: Files<'p>,
    /// Nobody else has it while a job of a script runs.
    pub images: &'p dyn Images,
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
    /// Where a command line reads what a script prints.
    pub console: &'p Console,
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

/// How often it looks whether a command line has room for more.
const READS: u64 = 5;

/// Reading a file that takes longer than this says how far it is.
const PATIENCE: u64 = 300;

/// Whoever runs scripts has one of these, for as long as the device is on.
pub struct Engine<'p, M> {
    machine: M,
    classes: Classes,
    /// What it is of, when one is there. The place stays, because it is more than the stack has room for.
    life: Life,
    has_life: bool,
    /// Where the block of the script is while something else has its memory.
    away: Option<Away>,
    printed: Printed<'p>,
    /// The [`Run::turn`] that the script is in, and how much of what the person did in it was heard.
    turn: u32,
    heard: u32,
    /// The last script that did something that its page had not said, and what that was.
    learned: Option<(Line, Uses)>,
}

/// What the area has of a script, since this job began.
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
struct Turn<'t, 'b, 'p> {
    life: &'t mut Life,
    printed: &'t mut Printed<'b>,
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
impl<'p, M: Machine> Engine<'p, M> {
    /// The last that a script printed is in `printed`, as much as there is room for. Its own memory comes from the machine,
    /// and chance and the time of day from the device.
    pub fn new(machine: M, device: &'static Device, printed: &'p mut [u8]) -> Self {
        let classes = Classes::new(host::CLASSES);
        classes.use_device(device);
        Self {
            machine,
            classes,
            life: Life::default(),
            has_life: false,
            away: None,
            printed: Printed::new(printed),
            turn: 0,
            heard: 0,
            learned: None,
        }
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
        self.does(work, ports, changes, says).unwrap_or_else(Ending::from)
    }

    fn does(
        &mut self,
        work: &Work,
        ports: &mut Ports<'_>,
        changes: Changes<'_>,
        says: Says<'_>,
    ) -> Result<Ending, Halt> {
        match work {
            Work::List { folder, last } => self.list(folder, last.as_str(), ports.card(), says)?,
            Work::Read { path, from } => self.read(path.as_str(), *from, ports.card(), says)?,
            Work::Find { path, line } => find(path.as_str(), *line, ports.card(), says)?,
            Work::Printed { from } => {
                tell_part(says, &self.printed, part(&self.printed, *from), self.printed.count())?;
            }
            Work::Copy { path } => copies(path.as_str(), ports.card(), says)?,
            Work::Paths { folder, from } => self.paths(folder.as_str(), *from, ports.card(), says)?,
            Work::Check { path } => self.check(path, ports, says)?,
            Work::End => {
                if let Some(line) = self.paused().map(|life| life.stands) {
                    self.end(false, ports);
                    says.ends(line, self.printed.count() > 0)?;
                }
            }
            Work::Run(run) => {
                let console = ports.console;
                let done = self.run(run, ports, changes, says);
                self.rests(ports);
                console.is_over(done.map_or_else(Ending::from, |()| Ending::Done));
                done?;
            }
            Work::Try { line, uses, .. } => {
                let done = self.try_line(line, *uses, ports, says);
                self.rests(ports);
                done?;
            }
        }
        Ok(Ending::Done)
    }

    /// The script that was begun and did not end.
    fn paused(&self) -> Option<&Life> {
        self.there().filter(|life| !life.is_try)
    }

    /// What has the engine, and is not over.
    fn there(&self) -> Option<&Life> {
        Some(&self.life).filter(|life| self.has_life && life.has_failed.is_none())
    }

    /// What the job had besides the script is free for others.
    fn rests(&mut self, ports: &mut Ports<'_>) {
        if self.has_life {
            if self.life.devices.has_files_without(self.machine.kit()) {
                _ = self.machine.bring(ports.here.with(&Stop::new()), Extra::Device(Which::Storage));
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
            away.bring(&mut self.machine, self.life.language(), ports.card())?;
        }
        if let Some(away) = self.away.take() {
            away.forget(ports.card());
        }
        Ok(())
    }

    /// Loads the modules that the script has, as far as they are not there.
    fn brings(&mut self, here: Stand<'_>) -> Result<(), Halt> {
        let Self { machine, life, has_life: true, .. } = self else { return Ok(()) };
        while let Some(which) = life.devices.lacks(machine.kit()) {
            machine.bring(here, Extra::Device(which))?;
        }
        Ok(())
    }

    #[inline(never)]
    fn list(&self, folder: &crate::work::Way, last: &str, files: PlainFiles<'_>, says: Says<'_>) -> Result<(), Halt> {
        let mut first = None;
        if let Some(life) = self.paused().filter(|_| folder.as_str().is_empty()) {
            first = Some((life.path.clone(), true));
        } else if !last.is_empty() {
            first = files.find(on_card(last)?)?.map(|_| (Line::of(last), false));
        }
        if let Some((path, is_paused)) = &first {
            says.fact(Found::First { path: path.clone(), is_paused: *is_paused })?;
        }
        card::list(files, folder, first.as_ref().map_or("", |first| first.0.as_str()), says)
    }

    #[inline(never)]
    fn paths(&self, folder: &str, from: u32, files: PlainFiles<'_>, says: Says<'_>) -> Result<(), Halt> {
        let mut listed = card::paths(files, folder, from)?;
        listed.paused = self.paused().and_then(|life| Text::whole(life.path.as_str())).unwrap_or_default();
        Ok(says.fact(Found::Listed(listed))?)
    }

    #[inline(never)]
    fn read(&self, path: &str, from: u32, files: PlainFiles<'_>, says: Says<'_>) -> Result<(), Halt> {
        if let Some(life) = self.paused() {
            return Ok(says.is_paused(life)?);
        }
        let mut file = files.open(on_card(path)?)?;
        if from == 0 {
            let learned = self.learned.as_ref().filter(|learned| learned.0.as_str() == path);
            let uses = card::uses(files, &mut file)?;
            says.fact(Found::Script(learned.map_or(uses, |learned| uses.and(learned.1))))?;
        }
        card::read(files, &mut file, from, says)
    }

    /// Says what a script does and reads it as code, and runs nothing of it.
    #[inline(never)]
    fn check(&mut self, path: &Line, ports: &mut Ports<'_>, says: Says<'_>) -> Result<(), Halt> {
        let here = ports.here;
        let files = ports.card();
        let uses = card::uses(files, &mut files.open(on_card(path.as_str())?)?)?;
        let paused = self.paused().map(|life| life.path == *path);
        let (is_paused, is_read) = (paused == Some(true), paused.is_none());
        let mut checked = Checked { uses, is_paused, is_read, line: 0, about: Short::default() };
        if is_read {
            // The lines of "Try code" that were there go.
            self.begin(path.as_str(), uses, ports)?;
            let Self { machine, classes, life, has_life: true, .. } = self else { return Ok(()) };
            let mut look = |script: &mut dyn ScriptDoor, _: &mut dyn Library, _: &Kit| {
                // What is wrong with a file comes when it is started. Whatever else it does then goes no further than
                // its own memory, because nobody answers its calls.
                script.start();
                let event = (0..8).map(|_| script.run(1)).find(|event| !matches!(event, Event::Paused { .. }));
                if matches!(event, Some(Event::Failed(why)) if life::is_of_the_file(why)) {
                    checked.line = script.place(0).map_or(0, |place| place.line);
                    checked.about = texts::cut(script.subject());
                }
            };
            let done = read_file(machine, life, ports, says).and_then(|()| Ok(machine.run(here, classes, &mut look)?));
            self.end(false, ports);
            done?;
        }
        Ok(says.fact(Found::Checked(checked))?)
    }

    #[inline(never)]
    fn run(&mut self, run: &Run, ports: &mut Ports<'_>, changes: Changes<'_>, says: Says<'_>) -> Result<(), Halt> {
        // The same turn again is the same run, which something came in between of.
        let is_another = run.is_new && run.turn != self.turn;
        if let Some(life) = self.paused().filter(|life| is_another || life.path != run.path) {
            return Ok(says.is_paused(life)?);
        }
        if self.paused().is_none() {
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
        if let Some(life) = self.paused() {
            return Ok(says.is_paused(life)?);
        }
        // One that was stopped while it was busy does not hear of another line.
        if self.there().is_none_or(|life| life.wait().is_none() && life.wants.is_none()) {
            self.begin("", uses, ports)?;
        }
        self.goes_on(Goes::Line(line, uses), ports, &|| None, says)
    }

    /// Its page says more of this script the next time.
    #[inline(never)]
    fn learns(&mut self) {
        if let Some(one) = self.life.unsaid {
            self.learned = Some((self.life.path.clone(), self.life.said.with(one)));
        }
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
        life.is_sure |= is_sure;
        life.said = uses;
        if life.is_try && life.wants.is_none() {
            life.is_given_up = true;
        }
        let (before, seen) = (life.time, Seen::new(look, began));
        let mut turn = Turn { life, printed, ports, says, changes, line, heard, seen, began, before };
        if let Goes::Run(run) = goes {
            turn.hears_of(run);
        }
        let over = loop {
            match turn.fetches(machine) {
                // Nothing of it ran yet, so there is nothing to go on with.
                Err(halt @ Halt::Problem(_)) if matches!(turn.life.wants, Some(Wants::Script { load: None, .. })) => {
                    self.end(false, ports);
                    return Err(halt);
                }
                done => done?,
            }
            let mut came = None;
            machine.run(turn.says.here, classes, &mut |script, library, kit| {
                let goes = turn.goes(script, library, kit);
                if goes.is_err() {
                    turn.life.stands = turn.life.line(script);
                    turn.life.time = turn.now();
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
        self.learns();
        self.end(is_wrong, ports);
        if !is_wrong {
            ports.console.is_done();
            says.ends(0, has_printed)?;
        }
        Ok(())
    }
}

impl Turn<'_, '_, '_> {
    /// Has what the script wants before it goes on.
    fn fetches(&mut self, machine: &mut impl Machine) -> Result<(), Halt> {
        let (life, here) = (&mut *self.life, self.says.here);
        let brought = match life.wants {
            Some(Wants::Extra(Extra::Chore(chore))) => {
                // Its job is still there, so one that is stopped comes here again.
                life.wants = None;
                let mut done = Ok(());
                let loaded = machine.does(here, chore, &mut |does, here| {
                    done = life.devices.does_chore(does, self.ports, here);
                });
                done?;
                if loaded.is_err_and(|code| CardTrouble::of(code).is_none()) {
                    life.wants = Some(Wants::Extra(Extra::Chore(chore)));
                }
                Some(loaded)
            }
            Some(Wants::Extra(extra)) => Some(machine.bring(here, extra)),
            _ => life.devices.needs_now(machine.kit()).map(|which| machine.bring(here, Extra::Device(which))),
        };
        match brought {
            Some(Ok(())) => {
                if matches!(life.wants, Some(Wants::Extra(_))) {
                    (life.wants, life.read) = (None, Read::Later);
                }
                return self.fetches(machine);
            }
            // It is the memory that is full.
            Some(Err(ProblemCode::Full)) => life.read = Read::NoRoom,
            Some(Err(code)) if CardTrouble::of(code).is_some() => return Err(code.into()),
            Some(Err(_)) => (life.is_unopened, life.read) = (true, Read::Done),
            None if life.read == Read::Due => {
                read_file(machine, life, self.ports, self.says)?;
                life.read = Read::Done;
            }
            None => {}
        }
        Ok(())
    }

    /// The time of the script.
    fn now(&self) -> u64 {
        self.before + (self.ports.clock.now() - self.began)
    }

    /// Hears what the person did, and where they look.
    fn hears(&mut self) -> bool {
        let Some(Work::Run(next)) = (self.changes)() else { return false };
        self.hears_of(&next);
        true
    }

    fn hears_of(&mut self, run: &Run) {
        self.seen.look = run.look;
        for act in run.said.after(self.heard) {
            self.life.hear(act, &run.typed);
        }
    }

    /// Stands still while a command line reads what was printed.
    fn waits_for_reader(&mut self) {
        let (clock, stop) = (self.ports.clock, self.says.here.stop());
        while !self.ports.console.takes(self.printed) && stop.is_wanted() {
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
        if let Err(fault) = self.life.takes_up(script) {
            script.end(fault);
        }
        let here = self.says.here;
        loop {
            self.life.time = self.now();
            if !here.stop().is_wanted() {
                return Err(Halt::Stopped);
            }
            self.hears();
            let step = self.life.step(script, &mut Reach { printed: self.printed, ports: self.ports, kit });
            match step {
                Step::Over(why) => {
                    // Nobody has to hear it for that.
                    _ = match why {
                        Some(why) => self.tells_wrong(script, why),
                        None => self.tells_end(),
                    };
                    return Ok(Came::Over(why.is_some()));
                }
                Step::Wants if !self.takes(script, library)? => return Ok(Came::Wants),
                Step::Line => match self.line.take() {
                    Some(line) => {
                        self.printed.clear();
                        self.life.takes_line(line);
                    }
                    None => return Ok(Came::Line),
                },
                Step::Wants | Step::Busy | Step::Device(..) | Step::Rest(_) => {}
            }
            self.waits_for_reader();
            let is_busy = !matches!(step, Step::Rest(_) | Step::Device(_, true));
            let later = self.tells(script, is_busy)?;
            let next = match step {
                Step::Rest(next) => next,
                // What the script said before that is on the display first.
                Step::Device(_, true) if later.is_some() => None,
                step => {
                    if let Step::Device(which, _) = step {
                        if let Some(extra) = self.life.devices.needs_code(kit) {
                            self.life.wants = Some(Wants::Extra(extra));
                            return Ok(Came::Wants);
                        }
                        self.life.devices.does(which, script, kit, self.ports);
                    }
                    here.breathe()?;
                    continue;
                }
            };
            let next = next.map(|next| self.began + next.saturating_sub(self.before));
            let next = next.into_iter().chain(later).min();
            self.rests(next, &mut |turn, cx| turn.hears() || turn.life.devices.hears(cx, kit, turn.ports))?;
        }
    }

    /// Has what the script wants, if it does not have to be put down for that.
    #[inline(never)]
    fn takes(&mut self, script: &mut dyn ScriptDoor, library: &mut dyn Library) -> Result<bool, Halt> {
        match self.life.wants.take() {
            Some(Wants::Picture(path, call)) => {
                let Some(values) = script.values() else {
                    script.end(Fault::Busy);
                    return Ok(true);
                };
                let made = match picture(values, path.as_str(), self.ports.card()) {
                    Ok(Some(picture)) => self.life.gui.loaded(values, picture),
                    Ok(None) => Err(Refusal::BadPicture.fault()),
                    Err(Unread::Fault(fault)) => Err(fault),
                    Err(Unread::Halt(halt)) => {
                        let is_of_the_file = matches!(halt, Halt::Problem(code) if CardTrouble::of(code).is_none());
                        if !is_of_the_file {
                            self.life.wants = Some(Wants::Picture(path, call));
                            return Err(halt);
                        }
                        Err(Refusal::Unopened.fault())
                    }
                };
                match made.inspect_err(|_| values.blame(path.as_str())) {
                    Ok(picture) => _ = script.answer(call, picture),
                    Err(fault) => _ = script.fail(call, fault),
                }
            }
            Some(Wants::Part(part)) => {
                if let Err(code) = self.life.takes_part(script, library, self.says.here, part) {
                    self.life.wants = Some(Wants::Part(part));
                    return Err(code.into());
                }
            }
            wants => {
                (self.life.wants, self.life.read) = (wants, Read::Due);
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The last of what a line printed, and all of it for who reads along.
    fn tells_end(&mut self) -> Result<(), Stopped> {
        if self.life.is_try {
            tell_part(self.says, self.printed, part(self.printed, END), self.printed.count())?;
        }
        self.waits_for_reader();
        Ok(())
    }

    /// Why it stopped, while the script is still there to say so.
    #[inline(never)]
    fn tells_wrong(&mut self, script: &mut dyn ScriptDoor, why: Fault) -> Result<(), Stopped> {
        self.tells_end()?;
        let wrong = self.life.wrong(script, why, self.printed.count() > 0);
        self.ports.console.is_wrong(&wrong);
        self.says.fact(Found::Wrong(wrong))
    }

    /// Tells what the area does not have yet, and gives the time from which on there is more.
    fn tells(&mut self, script: &mut dyn ScriptDoor, is_busy: bool) -> Result<Option<u64>, Stopped> {
        let Self { life, printed, says, seen, .. } = self;
        let now = self.ports.clock.now();
        if !seen.hears_back && life.is_listening(Source::Before) {
            seen.hears_back = true;
            says.hears_back()?;
        }
        let asks = matches!(life.wait(), Some(Wait::File { .. } | Wait::Fits(_)));
        if !core::mem::replace(&mut seen.is_waiting, asks) && asks {
            tell_question(life, *says)?;
        }

        let view = if life.is_try { None } else { life.gui.seen().map(|(at, view)| (at, view.sort)) };
        let is_other = seen.changes != Some(life.gui.changes);
        let has_more = view.is_none() && seen.printed != printed.count();
        let looks_elsewhere = seen.told != Some(seen.look);
        if !is_other && !has_more && !looks_elsewhere {
            return Ok(None);
        }
        // Where the person looks is there at once, and the rest as often as anybody can read it.
        let next = seen.at.map_or(seen.began, |at| at + if view.is_none() { PRINTS } else { CHANGES });
        // What a script does in one go comes together, if it does not take long.
        let next = if is_busy { next + CHANGES } else { next };
        if now < next && !(looks_elsewhere && seen.at.is_some()) {
            return Ok(Some(next));
        }
        // In the middle of something nobody can look at its values. It is not there for long.
        let Some(values) = script.values() else { return Ok(Some(now)) };
        let values: &dyn Values = values;
        (seen.changes, seen.printed, seen.at) = (Some(life.gui.changes), printed.count(), Some(now));
        if is_other && !life.is_try {
            tell_screen(life, values, seen, *says)?;
        }
        seen.told = Some(seen.look);
        use host::Sort;
        match view {
            None => tell_part(*says, *printed, part(*printed, seen.look), printed.count())?,
            Some((at, Sort::Page | Sort::Question | Sort::Popup)) => {
                let text = life.gui.text(values, at);
                tell_part(*says, &text, part(&text, seen.look), text.range().end)?;
            }
            Some((at, Sort::Submenu | Sort::Menu | Sort::Buttons | Sort::Values)) => {
                let first = seen.look as usize;
                for row in first..life.gui.count(values, at).min(first.saturating_add(ROWS)) {
                    tell_row(life, values, (at, row), *says)?;
                }
            }
            Some((_, Sort::Widget | Sort::Panel)) if is_other => tell_dots(life, values, *says)?,
            Some(_) => {}
        }
        Ok(None)
    }
}

// Each of these has what it tells on the stack, and none of them that of the others.

#[inline(never)]
fn tell_question(life: &Life, says: Says<'_>) -> Result<(), Stopped> {
    match life.wait() {
        Some(Wait::File { files }) => says.fact(Found::Picks { folder: life.folder.clone(), files: files.clone() }),
        Some(Wait::Fits(fits)) => says.fact(Found::DoesNotFit(fits.clone())),
        _ => Ok(()),
    }
}

#[inline(never)]
fn tell_screen(life: &Life, values: &dyn Values, seen: &mut Seen, says: Says<'_>) -> Result<(), Stopped> {
    use crate::work::Screen;
    let shows = life.gui.shows(values);
    // Another screen begins where that one does, and the area says it when it is somewhere else.
    if seen.view.replace(shows.view).is_some_and(|view| view != shows.view) {
        let is_at_end = matches!(shows.what, Screen::Printed | Screen::Page { at_end: true, .. });
        seen.look = if is_at_end { END } else { 0 };
    }
    says.fact(Found::Shows(shows))
}

#[inline(never)]
fn tell_row(life: &Life, values: &dyn Values, (view, row): (u8, usize), says: Says<'_>) -> Result<(), Stopped> {
    says.fact(Found::Row(row as u32, life.gui.row(values, view, row)))
}

#[inline(never)]
fn tell_dots(life: &mut Life, values: &dyn Values, says: Says<'_>) -> Result<(), Stopped> {
    let mut frame = Frame::new();
    let is_upright = life.gui.draw(values, &mut frame);
    (0..1024).step_by(DOTS).try_for_each(|at| says.fact(Found::Dots(at as u16, dots(&frame, is_upright, at))))
}

#[inline(never)]
fn copies(path: &str, files: PlainFiles<'_>, says: Says<'_>) -> Result<(), Halt> {
    Ok(says.fact(Found::Copied(card::copy(files, path)?))?)
}

/// Says where a line of a file is, and what is around it.
#[inline(never)]
fn find(path: &str, line: u32, files: PlainFiles<'_>, says: Says<'_>) -> Result<(), Halt> {
    let mut file = files.open(on_card(path)?)?;
    let at = card::line_at(files, &mut file, line)?;
    says.fact(Found::LineAt(at))?;
    card::read(files, &mut file, at.saturating_sub(ROOM as u32 / 2), says)
}

/// The dots from this byte on, eight in each, from the picture as it is seen. An upright one is half as wide.
fn dots(frame: &Frame, is_upright: bool, from: usize) -> [u8; DOTS] {
    let width = if is_upright { 64 } else { 128 };
    core::array::from_fn(|place| {
        (0..8).fold(0, |byte, bit| {
            let dot = (from + place) * 8 + bit;
            let (x, y) = (dot % width, dot / width);
            // The display as it is built.
            let is_dark = if is_upright { frame.is_dark(y as _, (63 - x) as _) } else { frame.is_dark(x as _, y as _) };
            byte | u8::from(is_dark) << bit
        })
    })
}

impl Life {
    /// What its first file is written in, which says how large a reader it needs.
    fn language(&self) -> Language {
        // Who types a line can write the types of a value beside it.
        if self.is_try { Language::TypeScript } else { Language::of(self.path.as_str().as_bytes()) }
    }
}

impl Seen {
    const fn new(look: u32, began: u64) -> Self {
        Self {
            view: None,
            changes: None,
            printed: 0,
            look,
            told: None,
            at: None,
            began,
            hears_back: false,
            is_waiting: false,
        }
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

/// Reads the file that the script wants. A problem is one of the card itself, or of the script that the person runs. That
/// any other file is not there, the script hears.
#[inline(never)]
fn read_file(machine: &mut impl Machine, life: &mut Life, ports: &mut Ports<'_>, says: Says<'_>) -> Result<(), Halt> {
    let here = says.here;
    let (path, names) = match &life.wants {
        Some(Wants::Script { path, names, .. }) => (path.as_str(), *names),
        _ => ("", None),
    };
    let mut bytes = if path.is_empty() {
        Bytes::Text(if matches!(life.wants, Some(Wants::Console)) { host::CONSOLE } else { life.line.as_str() })
    } else {
        let files = ports.files.at(here);
        match on_card(path).map_err(Missed::from).and_then(|path| files.open(path)) {
            Ok(file) => Bytes::Card(files, file),
            Err(Missed::Stopped) => return Err(Halt::Stopped),
            Err(Missed::Card(error)) => {
                let code = problem(error);
                if matches!(life.wants, Some(Wants::Script { load: None, .. })) || CardTrouble::of(code).is_some() {
                    return Err(code.into());
                }
                life.is_unopened = true;
                return Ok(());
            }
        }
    };
    let whole = if let Bytes::Card(_, file) = &bytes { file.size() as u32 } else { 0 };
    let language = if path.is_empty() { Language::TypeScript } else { Language::of(path.as_bytes()) };
    let mut read = Err(Halt::Stopped);
    machine.read(here, path.as_bytes(), language, names, &mut |file| {
        read = feed(file, &mut bytes, whole, ports.clock, says);
    })?;
    read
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

/// Why there is no picture of a file.
enum Unread {
    Halt(Halt),
    Fault(Fault),
}

impl<H: Into<Halt>> From<H> for Unread {
    fn from(halt: H) -> Self {
        Self::Halt(halt.into())
    }
}

/// Makes a buffer of a picture: a byte for each of its sizes, and its dots. None when the file is none.
fn picture(
    values: &mut dyn Values,
    path: &str,
    files: PlainFiles<'_>,
) -> Result<Option<oxiflipper_script::Value>, Unread> {
    let mut file = files.open(on_card(path)?)?;
    let mut head = [0; gui::HEAD];
    if files.read(&mut file, 0, &mut head)? < head.len() {
        return Ok(None);
    }
    let [length, width, height] =
        [0, 4, 8].map(|at| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]));
    if !(1..=LARGEST).contains(&width) || !(1..=LARGEST).contains(&height) {
        return Ok(None);
    }
    let count = width.div_ceil(8) * height;
    if length < 8 + count || file.size() < u64::from(count) + gui::HEAD as u64 {
        return Ok(None);
    }
    let picture = values.new_space(false, 2 + count as usize).map_err(Unread::Fault)?;
    values.fill(picture, 0, &[width as u8, height as u8]);
    let mut at = 0;
    while at < count {
        let mut piece = [0; 128];
        let room = piece.len().min((count - at) as usize);
        let read = files.read(&mut file, gui::HEAD as u64 + u64::from(at), &mut piece[..room])?;
        if read == 0 {
            return Ok(None);
        }
        values.fill(picture, 2 + at as usize, &piece[..read]);
        at += read as u32;
    }
    Ok(Some(picture))
}

/// The most dots that a picture has each way, and the bytes of such a one.
const LARGEST: u32 = 128;
const PICTURE: usize = 2 + 16 * 128;
