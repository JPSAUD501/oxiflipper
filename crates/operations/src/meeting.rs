// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::{Future, pending, poll_fn};
use core::mem;
use core::str;
use core::task::{Context, Poll};

use embassy_futures::select::{Either, select};
use oxiflipper_app::Needs;
use oxiflipper_console::{Arguments, Around, Called, Command, Heard, Next, Page, Wrong};

use oxiflipper_ports::Stop;

use crate::{Errands, Takes, errands::Asking, turns::Refused};

/// How often the command line looks whether a work of a command that is not there is over, in milliseconds.
const LOOK_EVERY: u64 = 50;

/// A command whose arguments were read elsewhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Read {
    pub called: Called,
    pub needs: Option<Needs>,
    /// It goes on with what the last one left on.
    pub goes_on: bool,
}

impl Read {
    /// A line that nothing comes of.
    pub const NOTHING: Self = Self { called: Called::NOTHING, needs: None, goes_on: false };

    fn of<C: Takes>(run: &C::Run) -> Self {
        Self { called: Called::of::<C>(run), needs: C::needs(run), goes_on: C::goes_on(run) }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Ask {
    Read,
    /// At this time.
    Next(u64),
    Stop,
    Release,
}

pub(crate) enum Said {
    Read(Read),
    /// Something is wrong with the arguments, and the next piece says it.
    Wrong,
    Next(Next, Read),
    Done,
    /// There is nobody who could do it.
    Nobody,
    /// The device does not lend what it needs.
    Refused(Refused),
}

/// Where the command line, which is always there, and the code of a command meet. Neither has anything of the other: the
/// line of the console goes there and comes back, and what is only of the code stays there.
pub(crate) struct Meeting {
    errands: Errands<Ask, Said>,
    command: Cell<Option<Command>>,
    /// The line, on its way there or back. It has the arguments or a piece of the answer.
    line: Cell<Option<&'static mut [u8]>>,
    /// How much of the line that is.
    length: Cell<usize>,
    heard: RefCell<Heard>,
    /// How the command was after its last piece.
    called: Cell<Read>,
    is_over: Cell<bool>,
}

/// The line, for whoever does something with it. It goes back once this is dropped, also when nobody waits for what they do
/// any more.
struct Lent<'m> {
    meeting: &'m Meeting,
    bytes: &'static mut [u8],
}

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        self.meeting.lend(mem::take(&mut self.bytes));
        self.meeting.errands.wake_asker();
    }
}

impl Lent<'_> {
    fn text(&self) -> &str {
        str::from_utf8(&self.bytes[..self.meeting.length.get()]).unwrap_or_default()
    }

    /// Says that the last bytes of the line that is here are wrong, in the words of the command line.
    fn say_usage(&mut self, name: &str, usage: &str, left: usize) {
        const ILLEGAL: &str = ": illegal option -- ";
        let (before, length) = (name.len() + ILLEGAL.len(), self.meeting.length.get());
        let left = left.min(length).min(self.bytes.len().saturating_sub(before));
        self.bytes.copy_within(length - left..length, before);
        let mut page = Page::new(self.bytes);
        page.text(name).text(ILLEGAL).keep(left);
        self.meeting.length.set(page.text("\r\nusage: ").text(name).text(" ").text(usage).len());
    }
}

impl Meeting {
    pub const fn new() -> Self {
        Self {
            errands: Errands::new(),
            command: Cell::new(None),
            line: Cell::new(None),
            length: Cell::new(0),
            heard: RefCell::new(Heard::new()),
            called: Cell::new(Read::NOTHING),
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

    /// Asks whoever is there. [`Meeting::poll_said`] has the answer, while [`Meeting::asking`] is kept.
    pub fn ask(&self, ask: Ask) {
        self.errands.begin(Some(ask));
        if self.is_over.get() {
            self.errands.say(Said::Nobody);
        }
    }

    pub fn asking(&self) -> Asking<'_, Ask, Said> {
        Asking(&self.errands)
    }

    pub fn poll_said(&self, cx: &mut Context<'_>) -> Poll<Said> {
        self.errands.poll_said(cx)
    }

    /// The next command, for [`Ask::Read`]. Its arguments are this long, at the start of the line, and stay there until its
    /// first piece.
    pub fn put(&self, command: Command, length: usize) {
        self.command.set(Some(command));
        // What the command before did not read.
        self.heard.take();
        self.length.set(length);
    }

    /// Before [`Ask::Read`] and [`Ask::Next`]. Whoever lends it has nothing to write in until [`Meeting::line`] gives it
    /// back.
    pub fn lend(&self, line: &'static mut [u8]) {
        self.line.set(Some(line));
    }

    /// Waits until whoever had the line is done with it. That is so before they answer, and soon after nobody waits for
    /// their answer.
    pub async fn line(&self) -> &'static mut [u8] {
        poll_fn(|cx| self.errands.poll_asker(cx, || self.line.take())).await
    }

    fn lent(&self) -> Option<Lent<'_>> {
        self.line.take().map(|bytes| Lent { meeting: self, bytes })
    }

    /// Before and after [`Ask::Next`]: whoever is there gets what was typed, and then gives back what it did not take.
    pub fn swap(&self, heard: &mut Heard) {
        core::mem::swap(heard, &mut *self.heard.borrow_mut());
    }

    /// How much of the line is the piece of the answer that [`Ask::Next`] brought.
    pub fn length(&self) -> usize {
        self.length.get()
    }

    /// Does what the command line asks for, with these commands, for as long as this is there.
    pub async fn serve<C: Takes>(&self, commands: &mut C) -> ! {
        self.go_on(commands, &mut Err(Wrong::Unknown)).await
    }

    /// The same, where a command may have been read before.
    #[expect(clippy::await_holding_refcell_ref, reason = "whoever asked looks at it only once it has the answer")]
    pub async fn go_on<C: Takes>(&self, commands: &mut C, read: &mut Result<C::Run, Wrong>) -> ! {
        self.errands
            .run(async |ask| match ask {
                Ask::Read => {
                    *read = self.start(commands).await;
                    read.as_ref().map_or(Said::Wrong, |run| Said::Read(Read::of::<C>(run)))
                }
                Ask::Next(now) => {
                    let Some(line) = self.lent() else { return Said::Nobody };
                    let heard = &mut *self.heard.borrow_mut();
                    let mut page = Page::new(&mut *line.bytes);
                    let run = match read {
                        Ok(run) => run,
                        Err(Wrong::Say(text)) => {
                            let (first, rest) = text.split_at(text.floor_char_boundary(page.room()));
                            self.length.set(page.text(first).len());
                            *text = rest;
                            return Said::Next(if rest.is_empty() { Next::Done } else { Next::More }, Read::NOTHING);
                        }
                        // It is in the line.
                        Err(Wrong::Argument(..) | Wrong::Unknown) => return Said::Next(Next::Done, Read::NOTHING),
                    };
                    let next = commands.next(run, Around { now, heard, page: &mut page }).await;
                    self.length.set(page.len());
                    let called = Read::of::<C>(run);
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
                self.length.set(0);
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

    async fn start<C: Takes>(&self, commands: &mut C) -> Result<C::Run, Wrong> {
        let (command, mut line) = self.command.get().zip(self.lent()).ok_or(Wrong::Unknown)?;
        let mut arguments = Arguments::new(line.text());
        let started = commands.start(command, &mut arguments).await;
        let left = arguments.rest().len();
        if let Err(Wrong::Argument(name, usage)) = started {
            line.say_usage(name, usage, left);
        }
        started
    }
}
