// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::str;
use core::task::Poll;

use oxiflipper_app::Needs;
use oxiflipper_console::{
    Arguments, Around, Command, Effect, Ends, Heard, Hears, LONGEST_LINE, Next, Operation, Page, Wrong,
};

use crate::{Errands, Takes};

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
    /// What is wrong with the arguments is on the paper.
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

    /// Says what is wrong with the last bytes of the line that is here, in the words of the command line.
    fn say_wrong(&mut self, wrong: Wrong, left: usize) {
        let (name, usage) = match wrong {
            Wrong::Say(text) => {
                self.length = self.page().text(text).len();
                return;
            }
            Wrong::Argument(name, usage) => (name, usage),
            // Each of these commands has a name.
            Wrong::Unknown => return,
        };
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

    /// Lets the line be read. There is no command when it is wrong, and [`Meeting::print`] says why.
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
        self.print(page);
        Ok((next, called))
    }

    pub fn print(&self, page: &mut Page<'_>) {
        let paper = self.paper.borrow();
        page.raw(&paper.bytes[..paper.length]);
    }

    pub async fn stop(&self) {
        self.ask(Ask::Stop).await;
    }

    pub async fn release(&self) {
        self.ask(Ask::Release).await;
    }

    /// Does what the command line asks for, with these commands, for as long as this is there.
    #[expect(clippy::await_holding_refcell_ref, reason = "whoever asked looks at them only once it has the answer")]
    pub async fn serve<C: Takes>(&self, commands: &mut C) -> ! {
        let mut run = None;
        self.errands
            .run(async |ask| match ask {
                Ask::Read => match self.start(commands).await {
                    Some(started) => Said::Called(Called::of::<C>(run.insert(started))),
                    None => Said::Wrong,
                },
                Ask::Next(now) => {
                    let Some(run) = &mut run else { return Said::Nobody };
                    let (paper, heard) = (&mut *self.paper.borrow_mut(), &mut *self.heard.borrow_mut());
                    let mut page = paper.page();
                    let next = commands.next(run, Around { now, heard, page: &mut page }).await;
                    paper.length = page.len();
                    Said::Next(next, Called::of::<C>(run))
                }
                Ask::Stop => {
                    if let Some(run) = &mut run {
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

    #[expect(clippy::await_holding_refcell_ref, reason = "whoever asked looks at them only once it has the answer")]
    async fn start<C: Takes>(&self, commands: &mut C) -> Option<C::Run> {
        let command = self.command.get()?;
        let (started, left) = {
            let paper = self.paper.borrow();
            let mut arguments = Arguments::new(paper.text());
            let started = commands.start(&command, &mut arguments).await;
            (started, arguments.rest().len())
        };
        started.map_err(|wrong| self.paper.borrow_mut().say_wrong(wrong, left)).ok()
    }
}

/// Goes on with both until one of them is over.
pub(crate) async fn either<A, B>(one: impl Future<Output = A>, other: impl Future<Output = B>) -> Result<A, B> {
    let (mut one, mut other) = (pin!(one), pin!(other));
    poll_fn(|cx| match one.as_mut().poll(cx) {
        Poll::Ready(done) => Poll::Ready(Ok(done)),
        Poll::Pending => other.as_mut().poll(cx).map(Err),
    })
    .await
}
