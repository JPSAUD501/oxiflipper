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
//! - **A job can be dropped at any point.** What a script waits for is in its [`Life`], and never in the job.
//! - **A paused script gives its memory back** when something else needs it: [`Engine::put_away`]. It comes back by itself
//!   when the person goes on with it.
//! - **It does nothing outside without a yes.** A module that sends, types or drives a pin acts with the
//!   [permit](Drivers::permit) of the run, and a script whose page did not say so before the person started it ends.

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{Battery, Clock, Files, Images, Person, Random, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{Classes, Device, Event, Fault, FileDoor, Language, PAGE, Reading, ScriptDoor, Values};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{CardTrouble, Ending};

use crate::work::{Checked, END, Found, ROOM, ROWS, Refusal, Run, Said, Short, Uses, Work, Wrong};
use away::Away;
use card::{on_card, problem};
use devices::{Held, Which};
use life::{Life, Reach, Read, SLICE, Source, Step, Wait, Wants};
use texts::{Long, Printed, part, tell_part};

mod away;
mod badusb;
mod blebeacon;
mod card;
mod checks;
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
pub use console::{Console, Say};
pub use devices::Drivers;
pub use machine::{AtHand, Library, Machine, Shelf};

/// What the jobs ask of the device.
pub struct Ports<'p> {
    pub files: Files<'p>,
    /// Nobody else has it while a job of a script runs.
    pub images: &'p dyn Images,
    pub clock: &'p dyn Clock,
    pub battery: &'p dyn Battery,
    pub random: &'p dyn Random,
    /// The light, the vibration and the speaker.
    pub person: &'p dyn Person,
    /// What the person calls the device.
    pub name: &'p str,
    pub language: oxiflipper_ui::Language,
    /// Where a command line reads what a script prints.
    pub console: &'p Console,
    pub drivers: Drivers<'p>,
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
    life: Option<Life>,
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

/// Why the script does not have the engine any more.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the reason in")]
enum Came {
    /// Something has to be read.
    Wants,
    /// It ran the line that was typed.
    Line,
    Over(Option<Wrong>),
    Ended(Ending),
}

impl<'p, M: Machine> Engine<'p, M> {
    /// The last that a script printed is in `printed`, as much as there is room for. Its own memory comes from the machine,
    /// and chance and the time of day from the device.
    pub fn new(machine: M, device: &'static Device, printed: &'p mut [u8]) -> Self {
        let classes = Classes::new(host::CLASSES);
        classes.use_device(device);
        for table in Which::TABLES.iter().filter(|table| !table.is_empty()) {
            // There is room for three times as many.
            _ = classes.register(table);
        }
        Self {
            machine,
            classes,
            life: None,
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
    pub async fn put_away(&mut self, files: &mut Files<'_>) -> Result<(), ProblemCode> {
        if self.holds() {
            self.away = Some(Away::put(&mut self.machine, files).await?);
        }
        Ok(())
    }

    /// Does one work. `changes` gives the other values that it has in the meantime: see
    /// [`Changes`](oxiflipper_app::Changes).
    pub async fn work(
        &mut self,
        work: Work,
        ports: &mut Ports<'_>,
        changes: impl Fn() -> Option<Work>,
        stop: &Stop,
        tell: &Tell<'_, Found>,
    ) -> Ending {
        let result = match work {
            Work::List { folder, last } => {
                stop.race(|| self.list(&folder, last.as_str(), &mut ports.files, tell)).await.map(card_ending)
            }
            Work::Read { path, from } => {
                stop.race(|| self.read(path.as_str(), from, &mut ports.files, tell)).await.map(card_ending)
            }
            Work::Find { path, line } => {
                stop.race(|| find(path.as_str(), line, &mut ports.files, tell)).await.map(card_ending)
            }
            Work::Printed { from } => {
                tell_part(tell, &self.printed, part(&self.printed, from), self.printed.count()).await;
                Ok(Ending::Done)
            }
            Work::Copy { path } => {
                let copied = stop.race(|| card::copy(&mut ports.files, path.as_str())).await;
                match copied {
                    Ok(Ok(path)) => {
                        tell.fact(Found::Copied(path)).await;
                        Ok(Ending::Done)
                    }
                    Ok(Err(error)) => Ok(Ending::Failed(problem(error))),
                    Err(stopped) => Err(stopped),
                }
            }
            Work::Paths { folder, from } => {
                let listed = stop.race(|| card::paths(&mut ports.files, folder.as_str(), from)).await;
                match listed {
                    Ok(Ok(mut listed)) => {
                        listed.paused =
                            self.paused().and_then(|life| Text::whole(life.path.as_str())).unwrap_or_default();
                        tell.fact(Found::Listed(listed)).await;
                        Ok(Ending::Done)
                    }
                    Ok(Err(error)) => Ok(Ending::Failed(problem(error))),
                    Err(stopped) => Err(stopped),
                }
            }
            Work::Check { path } => return self.check(path, ports, stop, tell).await,
            Work::End => {
                if let Some(line) = self.paused().map(|life| life.stands) {
                    self.end(false, ports).await;
                    tell.fact(Found::Ended { line, has_printed: self.printed.count() > 0 }).await;
                }
                Ok(Ending::Done)
            }
            Work::Run(run) => {
                let console = ports.console;
                let ending = self.run(run, ports, changes, stop, tell).await;
                let ending = self.rests(ending, ports).await;
                console.is_over(ending);
                return ending;
            }
            Work::Try { line, uses, .. } => {
                let ending = self.try_line(line, uses, ports, stop, tell).await;
                return self.rests(ending, ports).await;
            }
        };
        result.unwrap_or(Ending::Stopped)
    }

    /// The script that was begun and did not end.
    fn paused(&self) -> Option<&Life> {
        self.there().filter(|life| !life.is_try)
    }

    /// What has the engine, and is not over.
    fn there(&self) -> Option<&Life> {
        self.life.as_ref().filter(|life| life.has_failed.is_none())
    }

    /// What the job had besides the script is free for others.
    async fn rests(&mut self, ending: Ending, ports: &mut Ports<'_>) -> Ending {
        if let Some(life) = &mut self.life {
            life.devices.rests(ports).await;
        }
        ending
    }

    /// Lets go of the script, whatever it was doing, and ends what it began with the device.
    async fn end(&mut self, has_failed: bool, ports: &mut Ports<'_>) {
        self.machine.free();
        if let Some(life) = &mut self.life {
            let has_failed = *life.has_failed.get_or_insert(has_failed);
            life.devices.ends(has_failed, ports).await;
        }
        self.life = None;
        if let Some(away) = self.away.take() {
            away.forget(&mut ports.files).await;
        }
    }

    /// Another script in the place of the one that was there.
    async fn begin(&mut self, path: Line, said: Uses, ports: &mut Ports<'_>) -> Result<(), ProblemCode> {
        self.end(false, ports).await;
        self.printed.clear();
        let life = Life::new(path, said);
        self.machine.begin(life.language()).await?;
        self.life = Some(life);
        Ok(())
    }

    async fn list(
        &self,
        folder: &crate::work::Way,
        last: &str,
        files: &mut Files<'_>,
        tell: &Tell<'_, Found>,
    ) -> Result<(), Error> {
        let mut first = None;
        if let Some(life) = self.paused().filter(|_| folder.as_str().is_empty()) {
            first = Some((life.path.clone(), true));
        } else if !last.is_empty() {
            match files.stat(on_card(last)?).await {
                Ok(_) => first = Some((Line::of(last), false)),
                Err(Error::NotFound) => {}
                Err(error) => return Err(error),
            }
        }
        if let Some((path, is_paused)) = &first {
            tell.fact(Found::First { path: path.clone(), is_paused: *is_paused }).await;
        }
        card::list(files, folder, first.as_ref().map_or("", |first| first.0.as_str()), tell).await
    }

    async fn read(&self, path: &str, from: u32, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Error> {
        if let Some(life) = self.paused() {
            tell.fact(life.is_paused()).await;
            return Ok(());
        }
        let mut file = files.open(on_card(path)?).await?;
        if from == 0 {
            let learned = self.learned.as_ref().filter(|learned| learned.0.as_str() == path);
            let uses = card::uses(files, &mut file).await?;
            tell.fact(Found::Script(learned.map_or(uses, |learned| uses.and(learned.1)))).await;
        }
        card::read(files, &mut file, from, tell).await
    }

    /// Says what a script does and reads it as code, and runs nothing of it.
    async fn check(&mut self, path: Line, ports: &mut Ports<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
        let uses = async {
            let mut file = ports.files.open(on_card(path.as_str())?).await?;
            card::uses(&mut ports.files, &mut file).await
        };
        let uses = match uses.await {
            Ok(uses) => uses,
            Err(error) => return Ending::Failed(problem(error)),
        };
        let paused = self.paused().map(|life| life.path == path);
        let (is_paused, is_read) = (paused == Some(true), paused.is_none());
        let mut checked = Checked { uses, is_paused, is_read, line: 0, about: Short::default() };
        if is_read {
            // The lines of "Try code" that were there go.
            if let Err(code) = self.begin(path, uses, ports).await {
                return Ending::Failed(code);
            }
            let Self { machine, classes, life: Some(life), .. } = self else { return Ending::Done };
            let wrong = match read_file(machine, life, ports, stop, tell).await {
                Ok(true) => {
                    let look = async |script: &mut dyn ScriptDoor, _: &mut M::Library| {
                        // What is wrong with a file comes when it is started. Whatever else it does then goes no further than
                        // its own memory, because nobody answers its calls.
                        script.start();
                        let event = (0..8).map(|_| script.run(1)).find(|event| !matches!(event, Event::Paused { .. }));
                        let is_wrong = matches!(event, Some(Event::Failed(why)) if life::is_of_the_file(why));
                        is_wrong.then(|| (script.place(0).map_or(0, |place| place.line), texts::cut(script.subject())))
                    };
                    machine.run(classes, look).await
                }
                Ok(false) => return Ending::Stopped,
                Err(code) => Err(code),
            };
            self.end(false, ports).await;
            match wrong {
                Ok(Some((line, about))) => (checked.line, checked.about) = (line, about),
                Ok(None) => {}
                Err(code) => return Ending::Failed(code),
            }
        }
        tell.fact(Found::Checked(checked)).await;
        Ending::Done
    }

    async fn run(
        &mut self,
        run: Run,
        ports: &mut Ports<'_>,
        changes: impl Fn() -> Option<Work>,
        stop: &Stop,
        tell: &Tell<'_, Found>,
    ) -> Ending {
        // The same turn again is the same run, which something came in between of.
        let is_another = run.is_new && run.turn != self.turn;
        if let Some(life) = self.paused().filter(|life| is_another || life.path != run.path) {
            tell.fact(life.is_paused()).await;
            return Ending::Done;
        }
        if self.paused().is_none() && !run.is_new {
            return Ending::Failed(ProblemCode::NotFound);
        }
        if self.paused().is_none()
            && let Err(code) = self.begin(run.path.clone(), run.uses, ports).await
        {
            return Ending::Failed(code);
        }
        if run.turn != self.turn {
            (self.turn, self.heard) = (run.turn, 0);
        }
        self.goes_on(run, None, ports, changes, stop, tell).await
    }

    async fn try_line(
        &mut self,
        line: Line,
        uses: Uses,
        ports: &mut Ports<'_>,
        stop: &Stop,
        tell: &Tell<'_, Found>,
    ) -> Ending {
        if let Some(life) = self.paused() {
            tell.fact(life.is_paused()).await;
            return Ending::Done;
        }
        // One that was stopped while it was busy does not hear of another line.
        if self.there().is_none_or(|life| life.wait().is_none() && life.wants.is_none())
            && let Err(code) = self.begin(Line::default(), uses, ports).await
        {
            return Ending::Failed(code);
        }
        let run = Run {
            path: Line::default(),
            turn: self.turn,
            is_new: false,
            is_sure: true,
            uses,
            said: Said::default(),
            typed: Line::default(),
            look: END,
        };
        self.goes_on(run, Some(line), ports, || None, stop, tell).await
    }

    /// Runs what is there until it ends or has to stop.
    async fn goes_on(
        &mut self,
        mut run: Run,
        mut line: Option<Line>,
        ports: &mut Ports<'_>,
        changes: impl Fn() -> Option<Work>,
        stop: &Stop,
        tell: &Tell<'_, Found>,
    ) -> Ending {
        let Self { machine, classes, life: Some(life), away, printed, heard, .. } = self else {
            return Ending::Failed(ProblemCode::Failed);
        };
        if let Some(there) = away {
            if let Err(code) = there.bring(machine, life.language(), &mut ports.files).await {
                // Without the card it can come back later, and in any other case it is over.
                if CardTrouble::of(code).is_none() {
                    self.end(true, ports).await;
                }
                return Ending::Failed(code);
            }
            if let Some(there) = away.take() {
                there.forget(&mut ports.files).await;
            }
        }
        let (clock, began, before) = (ports.clock, ports.clock.now(), life.time);
        let mut seen = Seen {
            view: None,
            changes: None,
            printed: 0,
            look: run.look,
            told: None,
            at: None,
            began,
            hears_back: false,
            is_waiting: false,
        };
        let mut held = Held::new(ports);
        life.is_sure |= run.is_sure;
        life.said = run.uses;
        if life.is_try && life.wants.is_none() {
            life.is_given_up = true;
        }
        let over = loop {
            if let Some(Wants::Code(code)) = life.wants {
                match machine.bring(code).await {
                    Ok(()) => (life.wants, life.read) = (None, Read::Later),
                    Err(code) if CardTrouble::of(code).is_some() => return Ending::Failed(code),
                    Err(ProblemCode::Full) => life.read = Read::NoRoom,
                    Err(_) => (life.is_unopened, life.read) = (true, Read::Done),
                }
            } else if life.read == Read::Due {
                match read_file(machine, life, ports, stop, tell).await {
                    Ok(true) => life.read = Read::Done,
                    Ok(false) => return Ending::Stopped,
                    Err(code) => {
                        // Nothing of it ran yet, so there is nothing to go on with.
                        if matches!(life.wants, Some(Wants::Script { load: None, .. })) {
                            self.end(false, ports).await;
                        }
                        return Ending::Failed(code);
                    }
                }
            }
            let console = ports.console;
            let came = machine.run(classes, async |script, library| {
                if let Err(fault) = life.takes_up(script) {
                    script.end(fault);
                }
                loop {
                    let now = clock.now();
                    life.time = before + (now - began);
                    if !stop.is_wanted() {
                        life.stands = life.line(script);
                        return Came::Ended(Ending::Stopped);
                    }
                    if let Some(Work::Run(next)) = changes() {
                        (seen.look, run) = (next.look, next);
                    }
                    for act in run.said.after(heard) {
                        life.hear(act, &run.typed);
                    }
                    let Ports { battery, random, name, language, .. } = *ports;
                    let step =
                        life.step(script, &mut Reach { printed, battery, random, name, language, held: &mut held });
                    match step {
                        Step::Over(wrong) => return Came::Over(wrong),
                        Step::Wants => match life.wants.take() {
                            Some(Wants::Picture(path, call)) => match picture(&path, &mut ports.files).await {
                                Ok((bytes, count)) => life.takes_picture(script, call, &path, bytes.get(..count)),
                                Err(error) if CardTrouble::of(problem(error)).is_some() => {
                                    life.wants = Some(Wants::Picture(path, call));
                                    life.stands = life.line(script);
                                    return Came::Ended(Ending::Failed(problem(error)));
                                }
                                Err(_) => life.takes_picture(script, call, &path, None),
                            },
                            Some(Wants::Part(part)) => {
                                if let Err(code) = life.takes_part(script, library, part).await {
                                    life.wants = Some(Wants::Part(part));
                                    life.stands = life.line(script);
                                    return Came::Ended(Ending::Failed(code));
                                }
                            }
                            wants => {
                                (life.wants, life.read) = (wants, Read::Due);
                                return Came::Wants;
                            }
                        },
                        Step::Line => match line.take() {
                            Some(line) => {
                                printed.clear();
                                life.takes_line(line);
                            }
                            None => return Came::Line,
                        },
                        Step::Busy | Step::Device(..) | Step::Rest(_) => {}
                    }
                    while !console.takes(printed) && stop.is_wanted() {
                        rest(clock, stop, Some(clock.now() + READS), |_| false).await;
                    }
                    let is_busy = !matches!(step, Step::Rest(_) | Step::Device(_, true));
                    let later = seen.tell(script, life, printed, now, is_busy, tell).await;
                    let next = match step {
                        Step::Rest(next) => next,
                        // What the script said before that is on the display first.
                        Step::Device(_, true) if later.is_some() => None,
                        Step::Device(which, _) => {
                            // When it is stopped, this part is done again later.
                            _ = stop.race(|| life.devices.does(which, script, &mut held, ports)).await;
                            breathe().await;
                            continue;
                        }
                        _ => {
                            breathe().await;
                            continue;
                        }
                    };
                    let next = next.map(|next| began + next.saturating_sub(before));
                    let next = next.into_iter().chain(later).min();
                    rest(clock, stop, next, |cx| {
                        if let Some(Work::Run(next)) = changes() {
                            (seen.look, run) = (next.look, next);
                            return true;
                        }
                        life.devices.hears(cx, &mut held)
                    })
                    .await;
                }
            });
            match came.await {
                Ok(Came::Wants) => {}
                Ok(Came::Line) => break None,
                Ok(Came::Over(wrong)) => break Some(wrong),
                Ok(Came::Ended(ending)) => return ending,
                Err(code) => return Ending::Failed(code),
            }
        };
        if life.is_try {
            tell_part(tell, printed, part(printed, END), printed.count()).await;
        }
        let Some(wrong) = over else { return Ending::Done };
        while !ports.console.takes(printed) && stop.is_wanted() {
            rest(clock, stop, Some(clock.now() + READS), |_| false).await;
        }
        let has_printed = printed.count() > 0;
        if let Some(one) = life.unsaid {
            self.learned = Some((life.path.clone(), life.said.with(one)));
        }
        self.end(wrong.is_some(), ports).await;
        match wrong {
            Some(wrong) => {
                ports.console.is_wrong(&wrong);
                tell.fact(Found::Wrong(wrong)).await;
            }
            None => {
                ports.console.is_done();
                tell.fact(Found::Ended { line: 0, has_printed }).await;
            }
        }
        Ending::Done
    }
}

impl Life {
    fn is_paused(&self) -> Found {
        Found::Paused { path: self.path.clone(), hears_back: self.is_listening(Source::Before) }
    }

    /// What its first file is written in, which says how large a reader it needs.
    fn language(&self) -> Language {
        // Who types a line can write the types of a value beside it.
        if self.is_try { Language::TypeScript } else { Language::of(self.path.as_str().as_bytes()) }
    }
}

impl Seen {
    /// Tells what the area does not have yet, and gives the time from which on there is more.
    async fn tell(
        &mut self,
        script: &mut dyn ScriptDoor,
        life: &mut Life,
        printed: &Printed<'_>,
        now: u64,
        is_busy: bool,
        tell: &Tell<'_, Found>,
    ) -> Option<u64> {
        if !self.hears_back && life.is_listening(Source::Before) {
            self.hears_back = true;
            tell.fact(Found::HearsBack).await;
        }
        let asks = match life.wait() {
            Some(Wait::File { folder, files }) => Some(Found::Picks { folder: folder.clone(), files: files.clone() }),
            Some(Wait::Fits(fits)) => Some(Found::DoesNotFit(fits.clone())),
            _ => None,
        };
        let was_waiting = core::mem::replace(&mut self.is_waiting, asks.is_some());
        if let Some(asks) = asks.filter(|_| !was_waiting) {
            tell.fact(asks).await;
        }

        let view = if life.is_try { None } else { life.gui.seen().map(|(at, view)| (at, view.sort)) };
        let is_other = self.changes != Some(life.gui.changes);
        let has_more = view.is_none() && self.printed != printed.count();
        let looks_elsewhere = self.told != Some(self.look);
        if !is_other && !has_more && !looks_elsewhere {
            return None;
        }
        // Where the person looks is there at once, and the rest as often as anybody can read it.
        let next = self.at.map_or(self.began, |at| at + if view.is_none() { PRINTS } else { CHANGES });
        // What a script does in one go comes together, if it does not take long.
        let next = if is_busy { next + CHANGES } else { next };
        if now < next && !(looks_elsewhere && self.at.is_some()) {
            return Some(next);
        }
        // In the middle of something nobody can look at its values. It is not there for long.
        let Some(values) = script.values() else { return Some(now) };
        let values: &dyn Values = values;
        (self.changes, self.printed, self.at) = (Some(life.gui.changes), printed.count(), Some(now));
        if is_other && !life.is_try {
            let shows = life.gui.shows(values);
            // Another screen begins where that one does, and the area says it when it is somewhere else.
            if self.view.replace(shows.view).is_some_and(|view| view != shows.view) {
                use crate::work::Screen;
                let is_at_end = matches!(shows.what, Screen::Printed | Screen::Page { at_end: true, .. });
                self.look = if is_at_end { END } else { 0 };
            }
            tell.fact(Found::Shows(shows)).await;
        }
        self.told = Some(self.look);
        use host::Sort;
        match view {
            None => tell_part(tell, printed, part(printed, self.look), printed.count()).await,
            Some((at, Sort::Page | Sort::Question | Sort::Popup)) => {
                let text = life.gui.text(values, at);
                tell_part(tell, &text, part(&text, self.look), text.range().end).await;
            }
            Some((at, Sort::Submenu | Sort::Menu | Sort::Buttons | Sort::Values)) => {
                let first = self.look as usize;
                for row in first..life.gui.count(values, at).min(first.saturating_add(ROWS)) {
                    tell.fact(Found::Row(row as u32, life.gui.row(values, at, row))).await;
                }
            }
            Some((_, Sort::Widget | Sort::Panel)) if is_other => {
                let bits = life.gui.bits(values);
                for (piece, at) in bits.as_chunks().0.iter().zip((0..).step_by(crate::work::DOTS)) {
                    tell.fact(Found::Dots(at, *piece)).await;
                }
            }
            Some(_) => {}
        }
        None
    }
}

fn card_ending(result: Result<(), Error>) -> Ending {
    result.map_or_else(|error| Ending::Failed(problem(error)), |()| Ending::Done)
}

async fn find(path: &str, line: u32, files: &mut Files<'_>, tell: &Tell<'_, Found>) -> Result<(), Error> {
    let mut file = files.open(on_card(path)?).await?;
    let at = card::line_at(files, &mut file, line).await?;
    tell.fact(Found::LineAt(at)).await;
    card::read(files, &mut file, at.saturating_sub(ROOM as u32 / 2), tell).await
}

/// The bytes of a file that is read as code.
enum Bytes<'f, 'p> {
    Card(&'f mut Files<'p>, File),
    /// They are at hand.
    Text(&'f str),
}

impl Bytes<'_, '_> {
    async fn read(&mut self, at: u32, into: &mut [u8]) -> Result<usize, Error> {
        match self {
            Self::Card(files, file) => files.read(file, at.into(), into).await,
            Self::Text(text) => {
                let rest = text.as_bytes().get(at as usize..).unwrap_or_default();
                into.iter_mut().zip(rest).for_each(|(place, byte)| *place = *byte);
                Ok(rest.len().min(into.len()))
            }
        }
    }
}

/// Reads the file that the script wants. Says whether that was done, and not stopped. A problem is one of the card itself, or
/// of the script that the person runs. That any other file is not there, the script hears.
async fn read_file(
    machine: &mut impl Machine,
    life: &mut Life,
    ports: &mut Ports<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<bool, ProblemCode> {
    let mut names = None;
    let mut path = Line::default();
    match &life.wants {
        Some(Wants::Script { path: file, names: own, .. }) => (path, names) = (file.clone(), *own),
        Some(Wants::Line(_) | Wants::Console | Wants::Part(_) | Wants::Code(_) | Wants::Picture(..)) | None => {}
    }
    let mut bytes = if path.as_str().is_empty() {
        Bytes::Text(if matches!(life.wants, Some(Wants::Console)) { host::CONSOLE } else { life.line.as_str() })
    } else {
        let there = async { ports.files.open(on_card(path.as_str())?).await };
        match there.await {
            Ok(file) => Bytes::Card(&mut ports.files, file),
            Err(error) => {
                let code = problem(error);
                if matches!(life.wants, Some(Wants::Script { load: None, .. })) || CardTrouble::of(code).is_some() {
                    return Err(code);
                }
                life.is_unopened = true;
                return Ok(true);
            }
        }
    };
    let whole = if let Bytes::Card(_, file) = &bytes { file.size() as u32 } else { 0 };
    let language = if path.as_str().is_empty() { Language::TypeScript } else { Language::of(path.as_str().as_bytes()) };
    let (clock, began) = (ports.clock, ports.clock.now());
    let read = machine.read(path.as_str().as_bytes(), language, names, async |file: &mut dyn FileDoor| {
        let mut page = [0; PAGE];
        // It is read twice.
        let (mut last, mut round) = (0, 0);
        while stop.is_wanted() {
            match file.read(SLICE) {
                Reading::Done => return Ok(true),
                Reading::Paused => breathe().await,
                Reading::Page(at) => {
                    let count = bytes.read(at, &mut page).await.map_err(problem)?;
                    file.give(page.get(..count).unwrap_or_default());
                    round += u32::from(at == 0 && last > 0) * whole;
                    last = last.max(at);
                    if clock.now() >= began + PATIENCE {
                        tell.progress((round + at).min(2 * whole), 2 * whole);
                    }
                }
            }
        }
        Ok(false)
    });
    read.await?
}

/// The bytes of a picture, as many as the largest one has.
async fn picture(path: &Line, files: &mut Files<'_>) -> Result<([u8; PICTURE], usize), Error> {
    let mut file = files.open(on_card(path.as_str())?).await?;
    let mut bytes = [0; PICTURE];
    let count = files.read(&mut file, 0, &mut bytes).await?;
    Ok((bytes, count))
}

const PICTURE: usize = gui::HEAD + 16 * 128;

impl Life {
    /// The bytes of a picture are there, or the file is not.
    fn takes_picture(
        &mut self,
        script: &mut dyn ScriptDoor,
        call: oxiflipper_script::CallId,
        path: &Line,
        bytes: Option<&[u8]>,
    ) {
        let Some(values) = script.values() else { return script.end(Fault::Busy) };
        let made = match bytes {
            Some(bytes) => self.gui.loaded(values, bytes),
            None => Err(Refusal::Unopened.fault()),
        };
        let made = made.inspect_err(|_| values.blame(path.as_str()));
        match made {
            Ok(picture) => _ = script.answer(call, picture),
            Err(fault) => _ = script.fail(call, fault),
        }
    }
}

/// Waits until the job has to stop, the person did something, or it is this time.
async fn rest(clock: &dyn Clock, stop: &Stop, until: Option<u64>, mut hears: impl FnMut(&mut Context<'_>) -> bool) {
    poll_fn(|cx| {
        if !stop.is_wanted() || hears(cx) {
            return Poll::Ready(());
        }
        until.map_or(Poll::Pending, |until| clock.poll_until(cx, until))
    })
    .await;
}

/// Lets the others have a turn.
async fn breathe() {
    let mut is_next = false;
    poll_fn(|cx| {
        if core::mem::replace(&mut is_next, true) {
            return Poll::Ready(());
        }
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}
