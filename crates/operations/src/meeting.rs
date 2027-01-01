// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::{Future, pending};
use core::str;

use embassy_futures::select::{Either, select};
use oxiflipper_app::Needs;
use oxiflipper_console::{
    Arguments, Around, Command, Effect, Ends, Heard, Hears, LONGEST_LINE, Next, Operation, Page, Wrong,
};

use oxiflipper_ports::Stop;

use crate::{Errands, Takes};

/// How often the command line looks whether a work of a command that is not there is over, in milliseconds.
const LOOK_EVERY: u64 = 50;

/// What the command line has to know of a command whose arguments were read elsewhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Called {
    pub effect: Effect,
    pub needs_yes: Option<Operation>,
    pub hears: Hears,
    pub ends: Ends,
    pub needs: Option<Needs>,
    /// It goes on with what the last one left on.
    pub goes_on: bool,
}

impl Called {
    /// A line that nothing comes of.
    pub const NOTHING: Self = Self {
        effect: Effect::Open,
        needs_yes: None,
        hears: Hears::Stop,
        ends: Ends::WithPort,
        needs: None,
        goes_on: false,
    };

    fn of<C: Takes>(run: &C::Run) -> Self {
        Self {
            effect: C::effect(run),
            needs_yes: C::needs_yes(run),
            hears: C::hears(run),
            ends: C::ends(run),
            needs: C::needs(run),
            goes_on: C::goes_on(run),
        }
    }
}

#[derive(Clone, Copy)]
enum Ask {
    Read,
    /// At this time.
    Next(u64),
    Stop,
    Release,
}

enum Said {
    Called(Called),
    /// Something is wrong with the arguments, and the next piece says it.
    Wrong,
    Next(Next, Called),
    Done,
    /// There is nobody who could do it.
    Nobody,
}

/// The other side is not there, or not any more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Nobody;

/// A line that goes there, or a piece of an answer that comes back.
struct Paper {
    bytes: [u8; LONGEST_LINE],
    length: usize,
}

/// Where the command line, which is always there, and the code of a command meet. Neither has anything of the other: the
/// texts are copied, and what is only of the code stays there.
pub(crate) struct Meeting {
    errands: Errands<Ask, Said>,
    command: Cell<Option<Command>>,
    paper: RefCell<Paper>,
    heard: RefCell<Heard>,
    /// How the command was after its last piece.
    called: Cell<Called>,
    is_over: Cell<bool>,
}

impl Paper {
    fn page(&mut self) -> Page<'_> {
        self.length = 0;
        Page::new(&mut self.bytes)
    }

    fn text(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }

    /// Says that the last bytes of the line that is here are wrong, in the words of the command line.
    fn say_usage(&mut self, name: &str, usage: &str, left: usize) {
        const ILLEGAL: &str = ": illegal option -- ";
        let before = name.len() + ILLEGAL.len();
        let left = left.min(self.length).min(self.bytes.len().saturating_sub(before));
        self.bytes.copy_within(self.length - left..self.length, before);
        let mut page = self.page();
        page.text(name).text(ILLEGAL).keep(left);
        self.length = page.text("\r\nusage: ").text(name).text(" ").text(usage).len();
    }
}

impl Meeting {
    pub const fn new() -> Self {
        Self {
            errands: Errands::new(),
            command: Cell::new(None),
            paper: RefCell::new(Paper { bytes: [0; LONGEST_LINE], length: 0 }),
            heard: RefCell::new(Heard::new()),
            called: Cell::new(Called::NOTHING),
            is_over: Cell::new(true),
        }
    }

    /// Somebody comes to do it, and until then whoever asks waits.
    pub fn begin(&self) {
        self.is_over.set(false);
    }

    /// Nobody comes, or whoever was there left.
    pub fn end(&self) {
        self.is_over.set(true);
        self.errands.say(Said::Nobody);
    }

    async fn ask(&self, ask: Ask) -> Said {
        if self.is_over.get() { Said::Nobody } else { self.errands.ask(ask).await }
    }

    /// The line of the next command. It stays until its first piece.
    pub fn put(&self, command: &Command, arguments: &Arguments<'_>) {
        self.command.set(Some(*command));
        // What the command before did not read.
        self.heard.take();
        let mut paper = self.paper.borrow_mut();
        paper.length = paper.page().text(arguments.rest()).len();
    }

    /// Lets the line be read. There is no command when it is wrong, and [`Meeting::next`] says why.
    pub async fn read(&self) -> Result<Option<Called>, Nobody> {
        match self.ask(Ask::Read).await {
            Said::Called(called) => Ok(Some(called)),
            Said::Nobody => Err(Nobody),
            _ => Ok(None),
        }
    }

    /// The next piece of the answer, and how the command is from here on.
    pub async fn next(&self, around: Around<'_, '_>, hears: Hears) -> Result<(Next, Called), Nobody> {
        let Around { now, heard, page } = around;
        // What is typed ahead stays with the command line.
        let takes = hears == Hears::All;
        if takes {
            core::mem::swap(heard, &mut *self.heard.borrow_mut());
        }
        let said = self.ask(Ask::Next(now)).await;
        if takes {
            *heard = core::mem::take(&mut *self.heard.borrow_mut());
        }
        let Said::Next(next, called) = said else { return Err(Nobody) };
        let paper = self.paper.borrow();
        page.raw(&paper.bytes[..paper.length]);
        Ok((next, called))
    }

    pub async fn stop(&self) {
        self.ask(Ask::Stop).await;
    }

    pub async fn release(&self) {
        self.ask(Ask::Release).await;
    }

    /// Does what the command line asks for, with these commands, for as long as this is there.
    pub async fn serve<C: Takes>(&self, commands: &mut C) -> ! {
        self.go_on(commands, &mut Err(Wrong::Unknown)).await
    }

    /// The same, where a command may have been read before.
    #[expect(clippy::await_holding_refcell_ref, reason = "whoever asked looks at them only once it has the answer")]
    pub async fn go_on<C: Takes>(&self, commands: &mut C, read: &mut Result<C::Run, Wrong>) -> ! {
        self.errands
            .run(async |ask| match ask {
                Ask::Read => {
                    *read = self.start(commands).await;
                    read.as_ref().map_or(Said::Wrong, |run| Said::Called(Called::of::<C>(run)))
                }
                Ask::Next(now) => {
                    let (paper, heard) = (&mut *self.paper.borrow_mut(), &mut *self.heard.borrow_mut());
                    let run = match read {
                        Ok(run) => run,
                        Err(Wrong::Say(text)) => {
                            let mut page = paper.page();
                            let (first, rest) = text.split_at(text.floor_char_boundary(page.room()));
                            paper.length = page.text(first).len();
                            *text = rest;
                            return Said::Next(if rest.is_empty() { Next::Done } else { Next::More }, Called::NOTHING);
                        }
                        // It is on the paper.
                        Err(Wrong::Argument(..) | Wrong::Unknown) => return Said::Next(Next::Done, Called::NOTHING),
                    };
                    let mut page = paper.page();
                    let next = commands.next(run, Around { now, heard, page: &mut page }).await;
                    paper.length = page.len();
                    let called = Called::of::<C>(run);
                    self.called.set(called);
                    Said::Next(next, called)
                }
                Ask::Stop => {
                    if let Ok(run) = read {
                        commands.stop(run).await;
                    }
                    Said::Done
                }
                Ask::Release => {
                    commands.release().await;
                    Said::Done
                }
            })
            .await
    }

    /// Answers for a command that is not there while `work` goes on for it: it has nothing new to say. From `until` on, and
    /// when the command is to stop, `stop` is told, and the end of a command waits for that of the work.
    pub async fn hold<T>(&self, until: Option<u64>, stop: &Stop, work: impl Future<Output = T>) -> T {
        let is_asked = Cell::new(false);
        let answers = self.errands.run(async |ask| match ask {
            Ask::Read => Said::Nobody,
            Ask::Next(now) => {
                if until.is_some_and(|until| until <= now) {
                    stop.stop();
                }
                self.paper.borrow_mut().length = 0;
                Said::Next(Next::At(now + LOOK_EVERY), self.called.get())
            }
            Ask::Stop | Ask::Release => {
                is_asked.set(true);
                stop.stop();
                pending().await
            }
        });
        let done = match select(work, answers).await {
            Either::First(done) => done,
            Either::Second(never) => never,
        };
        if is_asked.get() {
            self.errands.say(Said::Done);
        }
        done
    }

    #[expect(clippy::await_holding_refcell_ref, reason = "whoever asked looks at them only once it has the answer")]
    async fn start<C: Takes>(&self, commands: &mut C) -> Result<C::Run, Wrong> {
        let command = self.command.get().ok_or(Wrong::Unknown)?;
        let (started, left) = {
            let paper = self.paper.borrow();
            let mut arguments = Arguments::new(paper.text());
            let started = commands.start(&command, &mut arguments).await;
            (started, arguments.rest().len())
        };
        if let Err(Wrong::Argument(name, usage)) = started {
            self.paper.borrow_mut().say_usage(name, usage, left);
        }
        started
    }
}
