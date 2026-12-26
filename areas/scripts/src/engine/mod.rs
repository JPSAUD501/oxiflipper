// SPDX-License-Identifier: GPL-3.0-only

//! Does the [`Work`] of the area: reads the scripts of the card, runs one, and tells what comes of it.
//!
//! ```text
//! Work --> Engine --> Life (one script, and what it asked for) --> Script
//!            |          |
//!          Ports      Gui (its screens)
//! ```
//!
//! - **It outlives the area.** A job ends when the person pauses a script, and the script stays in here. The next job that
//!   says so goes on where it was.
//! - **A job can be dropped at any point.** What a script waits for is in its [`Life`], and never in the job.
//! - **It sends nothing.** The modules that would are not here yet, and a script that asks for one ends and says so.

use core::future::poll_fn;
use core::task::Poll;

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::{Battery, Clock, Files, Random, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::Fault;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{CardTrouble, Ending};

use crate::work::{END, Found, ROOM, ROWS, Refusal, Run, Said, Work};
use card::{on_card, problem};
use life::{Life, Reach, SLICE, Source, Step, Wait, Wants};
use texts::{Long, Printed, part, tell_part};

mod card;
mod drawing;
mod gui;
mod host;
mod life;
mod texts;

/// What the jobs ask of the device.
pub struct Ports<'p> {
    pub files: Files<'p>,
    pub clock: &'p dyn Clock,
    pub battery: &'p dyn Battery,
    pub random: &'p dyn Random,
    /// What the person calls the device.
    pub name: &'p str,
}

/// How often what a script prints is told, and how often a screen of it is. In milliseconds.
const PRINTS: u64 = 100;
const CHANGES: u64 = 50;

/// Whoever runs scripts has one of these, for as long as the device is on.
pub struct Engine<'m> {
    memory: Memory<'m>,
    printed: Printed,
    /// The [`Run::turn`] that the script is in, and how much of what the person did in it was heard.
    turn: u32,
    heard: u32,
}

#[allow(clippy::large_enum_variant, reason = "it is most of what this is, and there is no heap to put it in")]
enum Memory<'m> {
    Free(&'m mut [u8]),
    Used(Life<'m>),
    /// It was too little for any script.
    Gone,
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

impl<'m> Engine<'m> {
    /// All that a script makes has to fit in this memory. Momentum's own examples need 48 KB.
    pub const fn new(memory: &'m mut [u8]) -> Self {
        Self { memory: Memory::Free(memory), printed: Printed::new(), turn: 0, heard: 0 }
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
            Work::End => {
                if let Some(life) = self.paused() {
                    let line = life.line();
                    self.end();
                    tell.fact(Found::Ended { line, has_printed: self.printed.count() > 0 }).await;
                }
                Ok(Ending::Done)
            }
            Work::Run(run) => return self.run(run, ports, changes, stop, tell).await,
            Work::Try { line, .. } => return self.try_line(&line, ports, stop, tell).await,
        };
        result.unwrap_or(Ending::Stopped)
    }

    /// The script that was begun and did not end.
    const fn paused(&self) -> Option<&Life<'m>> {
        match &self.memory {
            Memory::Used(life) if !life.is_try => Some(life),
            _ => None,
        }
    }

    /// Lets go of the script, whatever it was doing.
    fn end(&mut self) {
        if let Memory::Used(_) = self.memory
            && let Memory::Used(life) = core::mem::replace(&mut self.memory, Memory::Gone)
        {
            self.memory = Memory::Free(life.script.end());
        }
    }

    /// Another script in the place of the one that was there.
    fn begin(&mut self, path: Line) -> Result<&mut Life<'m>, Fault> {
        self.end();
        self.printed.clear();
        if let Memory::Free(memory) = core::mem::replace(&mut self.memory, Memory::Gone) {
            self.memory = Memory::Used(Life::new(memory, path)?);
        }
        if let Memory::Used(life) = &mut self.memory { Ok(life) } else { Err(Fault::Memory) }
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
            tell.fact(Found::Script(card::uses(files, &mut file).await?)).await;
        }
        card::read(files, &mut file, from, tell).await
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
        if self.paused().is_none() {
            let begun = self.begin(run.path.clone()).and_then(|life| life.begin());
            if begun.is_err() {
                self.end();
                return Ending::Failed(ProblemCode::Failed);
            }
        }
        if run.turn != self.turn {
            (self.turn, self.heard) = (run.turn, 0);
        }
        self.goes_on(run, ports, changes, stop, tell).await
    }

    async fn try_line(&mut self, line: &Line, ports: &mut Ports<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
        if let Some(life) = self.paused() {
            tell.fact(life.is_paused()).await;
            return Ending::Done;
        }
        self.printed.clear();
        if !matches!(self.memory, Memory::Used(_)) {
            let Ok(life) = self.begin(Line::default()) else { return Ending::Failed(ProblemCode::Failed) };
            life.is_try = true;
        }
        if let Memory::Used(life) = &mut self.memory
            && let Err(why) = life.begin_line(line.as_str())
        {
            tell.fact(Found::Wrong(life.wrong(why, false))).await;
            return Ending::Done;
        }
        let run = Run {
            path: Line::default(),
            turn: self.turn,
            is_new: false,
            is_sure: true,
            said: Said::default(),
            typed: Line::default(),
            look: END,
        };
        self.goes_on(run, ports, || None, stop, tell).await
    }

    /// Runs what is there until it ends or has to stop.
    async fn goes_on(
        &mut self,
        mut run: Run,
        ports: &mut Ports<'_>,
        changes: impl Fn() -> Option<Work>,
        stop: &Stop,
        tell: &Tell<'_, Found>,
    ) -> Ending {
        let Memory::Used(life) = &mut self.memory else { return Ending::Failed(ProblemCode::Failed) };
        let (clock, began, before) = (ports.clock, ports.clock.now(), life.time);
        let mut file = None;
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
        life.is_sure |= run.is_sure;
        let result = loop {
            let now = clock.now();
            life.time = before + (now - began);
            if !stop.is_wanted() {
                return Ending::Stopped;
            }
            if let Some(Work::Run(next)) = changes() {
                (seen.look, run) = (next.look, next);
            }
            for act in run.said.after(&mut self.heard) {
                life.hear(act, &run.typed);
            }
            let step = if life.wants.is_some() {
                match feed(life, &mut ports.files, &mut file).await {
                    Ok(()) => Step::Busy,
                    Err((code, is_main)) => {
                        // Nothing of it ran yet, so there is nothing to go on with.
                        if is_main {
                            self.end();
                        }
                        return Ending::Failed(code);
                    }
                }
            } else {
                let Ports { battery, random, name, .. } = *ports;
                life.step(&mut Reach { printed: &mut self.printed, battery, random, name })
            };
            if let Step::Over(result) = step {
                break result;
            }
            let is_busy = matches!(step, Step::Busy);
            let later = seen.tell(life, &self.printed, now, is_busy, tell).await;
            match step {
                Step::Rest(next) => {
                    let next = next.map(|next| began + next.saturating_sub(before));
                    let next = next.into_iter().chain(later).min();
                    rest(clock, stop, next, || match changes() {
                        Some(Work::Run(next)) => {
                            (seen.look, run) = (next.look, next);
                            true
                        }
                        _ => false,
                    })
                    .await;
                }
                _ => breathe().await,
            }
        };
        let has_printed = self.printed.count() > 0;
        let wrong = result.err().map(|why| life.wrong(why, has_printed));
        if life.is_try {
            let printed = &self.printed;
            tell_part(tell, printed, part(printed, END), printed.count()).await;
        } else {
            self.end();
        }
        match wrong {
            Some(wrong) => tell.fact(Found::Wrong(wrong)).await,
            None if matches!(&self.memory, Memory::Used(_)) => {}
            None => tell.fact(Found::Ended { line: 0, has_printed }).await,
        }
        Ending::Done
    }
}

impl Life<'_> {
    fn is_paused(&self) -> Found {
        Found::Paused { path: self.path.clone(), hears_back: self.is_listening(Source::Before) }
    }
}

impl Seen {
    /// Tells what the area does not have yet, and gives the time from which on there is more.
    async fn tell(
        &mut self,
        life: &mut Life<'_>,
        printed: &Printed,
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
        (self.changes, self.printed, self.at) = (Some(life.gui.changes), printed.count(), Some(now));
        if is_other && !life.is_try {
            let shows = life.shows();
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
                let text = life.text(at);
                tell_part(tell, &text, part(&text, self.look), text.range().end).await;
            }
            Some((at, Sort::Submenu | Sort::Menu | Sort::Buttons | Sort::Values)) => {
                let first = self.look as usize;
                for row in first..life.rows(at).min(first.saturating_add(ROWS)) {
                    tell.fact(Found::Row(row as u32, life.row(at, row))).await;
                }
            }
            Some((_, Sort::Widget | Sort::Panel)) if is_other => {
                let bits = life.bits();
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

/// Reads a piece of what the script wants from the card. The problem is one of the card itself, or of the script that the
/// person runs, and then it comes with `true`.
async fn feed(life: &mut Life<'_>, files: &mut Files<'_>, open: &mut Option<File>) -> Result<(), (ProblemCode, bool)> {
    let (path, at, is_main) = match &life.wants {
        Some(Wants::Script { path, at, is_main, .. }) => (path.clone(), Some(*at), *is_main),
        Some(Wants::Picture(path)) => (path.clone(), None, false),
        None => return Ok(()),
    };
    let result = async {
        let mut file = match open.take() {
            Some(file) => file,
            None => files.open(on_card(path.as_str())?).await?,
        };
        let Some(at) = at else {
            let mut bytes = [0; gui::HEAD + 16 * 128];
            let count = files.read(&mut file, 0, &mut bytes).await?;
            life.wants = None;
            if let Err(why) = life.loaded(&bytes[..count]) {
                let why = match why {
                    oxiflipper_script::Failure::Module(why) => life.refuse(why, path.as_str().as_bytes()),
                    why => why,
                };
                life.script.fail(why);
            }
            return Ok(());
        };
        let mut bytes = [0; 256];
        let count = files.read(&mut file, at, &mut bytes).await?;
        if count == 0 {
            if let Err(why) = life.runs() {
                life.script.fail(why);
            }
            return Ok(());
        }
        let taken = life.script.read(&bytes[..count], SLICE);
        if let Some(Wants::Script { at, .. }) = &mut life.wants {
            *at += taken as u64;
        }
        *open = Some(file);
        Ok(())
    };
    let Err(error) = result.await else { return Ok(()) };
    let code = problem(error);
    if is_main || CardTrouble::of(code).is_some() {
        return Err((code, is_main));
    }
    life.wants = None;
    life.fail(Refusal::Unopened, path.as_str());
    Ok(())
}

/// Waits until the job has to stop, the person did something, or it is this time.
async fn rest(clock: &dyn Clock, stop: &Stop, until: Option<u64>, mut hears: impl FnMut() -> bool) {
    poll_fn(|cx| {
        if !stop.is_wanted() || hears() {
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
