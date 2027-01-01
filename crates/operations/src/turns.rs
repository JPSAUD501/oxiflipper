// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_app::{InUse, Loan, Needs, Runners};
use oxiflipper_console::Effect;
use oxiflipper_design::Text;
use oxiflipper_ports::WakerSlot;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{App, Permit, Shell};

use crate::{
    Settings,
    pins::{self, Board, Loans},
};

/// Why a command does not get what it needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Refused {
    /// A job of the device has it. [`Turns::holder`] has its name.
    ByJob,
    /// Something that goes on by itself has it.
    ByService,
    /// Because of the person, for this reason.
    Now(ProblemCode),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Turn {
    /// No command has anything.
    Free,
    /// One wants this, and the device did not answer yet.
    Wanted(Effect, Needs),
    Given(Effect),
    Refused(Refused),
    /// It had what it needed, and the person took it away.
    Stopped,
    /// It is over, and the device did not take it back yet.
    Over,
}

/// What a command may have of the device, between the one who asks for it and the [`Host`], which has the shell, and knows
/// what the person does and who has the radio.
pub struct Turns {
    turn: Cell<Turn>,
    /// The job of the device that had what the last command wanted.
    holder: Cell<Text<32>>,
    /// Back was pressed, and whoever has the command line did not hear it yet.
    is_news: Cell<bool>,
    pub(crate) permit: Cell<Option<Permit>>,
    settings: Cell<Settings>,
    /// Something came that the person did not see yet.
    has_notice: Cell<bool>,
    pub(crate) pins: Board,
    /// Whoever waits for the turn, on both sides.
    command: WakerSlot,
    host: WakerSlot,
    back: WakerSlot,
    /// Whoever has the job, for Back.
    job: WakerSlot,
}

impl Default for Turns {
    fn default() -> Self {
        Self::new()
    }
}

impl Turns {
    pub const fn new() -> Self {
        Self {
            turn: Cell::new(Turn::Free),
            holder: Cell::new(Text::EMPTY),
            is_news: Cell::new(false),
            permit: Cell::new(None),
            settings: Cell::new(Settings::USUAL),
            has_notice: Cell::new(false),
            pins: Board::new(),
            command: WakerSlot::new(),
            host: WakerSlot::new(),
            back: WakerSlot::new(),
            job: WakerSlot::new(),
        }
    }

    /// What the person chose, each time that it changes.
    pub fn know(&self, settings: Settings) {
        self.settings.set(settings);
    }

    pub(crate) fn settings(&self) -> Settings {
        self.settings.get()
    }

    /// Ready once the person pressed Back while a command has something. Its job hears it by itself. Whoever has the
    /// command line drops what it waits for and calls `stop` of the console. It is told once.
    pub fn poll_back(&self, cx: &mut Context<'_>) -> Poll<()> {
        self.back.register(cx.waker());
        if self.is_news.take() { Poll::Ready(()) } else { Poll::Pending }
    }

    /// Lets the device say that something came for the person.
    pub(crate) fn notice(&self) {
        self.has_notice.set(true);
        self.host.wake();
    }

    /// The name of the job that is in the way after [`Refused::ByJob`]. It is told once.
    pub(crate) fn holder(&self) -> Text<32> {
        self.holder.take()
    }

    pub(crate) fn wake_host(&self) {
        self.host.wake();
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.turn.get() == Turn::Stopped
    }

    /// For whoever has the job: ready once the person took away what it has.
    pub(crate) fn poll_stopped(&self, cx: &mut Context<'_>) -> Poll<()> {
        self.job.register(cx.waker());
        if self.is_stopped() { Poll::Ready(()) } else { Poll::Pending }
    }

    /// Waits for the device to say yes.
    pub(crate) async fn begin(&self, effect: Effect, needs: Needs) -> Result<(), Refused> {
        self.set(Turn::Wanted(effect, needs));
        poll_fn(|cx| match self.turn.get() {
            Turn::Refused(why) => {
                self.turn.set(Turn::Free);
                Poll::Ready(Err(why))
            }
            Turn::Wanted(..) => {
                self.command.register(cx.waker());
                Poll::Pending
            }
            _ => Poll::Ready(Ok(())),
        })
        .await
    }

    /// Gives back what the command had. Its job is over.
    pub(crate) fn end(&self) {
        self.permit.set(None);
        if self.turn.get() != Turn::Free {
            // Without a command the news is of the pins that somebody has, and whoever types still hears it.
            self.is_news.set(false);
            self.set(Turn::Over);
        }
    }

    fn set(&self, turn: Turn) {
        self.turn.set(turn);
        self.host.wake();
    }
}

/// The side of the device: it lends the radio, shows that a command acts, and hears Back.
pub struct Host<'r, W, F, const FACTS_OF: usize, const SIDES: usize> {
    turns: &'r Turns,
    runners: &'r Runners<W, F, FACTS_OF, SIDES>,
    loan: RefCell<Option<Loan<'r>>>,
    /// Of the pins that somebody has.
    pins: RefCell<Loans<'r>>,
    /// The display shows that a command does something.
    is_shown: Cell<bool>,
}

impl<'r, W, F, const FACTS_OF: usize, const SIDES: usize> Host<'r, W, F, FACTS_OF, SIDES> {
    /// `runners` has the jobs of the screens.
    pub const fn new(turns: &'r Turns, runners: &'r Runners<W, F, FACTS_OF, SIDES>) -> Self {
        Self {
            turns,
            runners,
            loan: RefCell::new(None),
            pins: RefCell::new([const { None }; _]),
            is_shown: Cell::new(false),
        }
    }

    /// Ready when a command wants something or gives something back, for whoever sleeps between two keys.
    pub fn poll_called(&self, cx: &mut Context<'_>) -> Poll<()> {
        let is_wanted = matches!(self.turns.turn.get(), Turn::Wanted(..) | Turn::Over);
        let is_over = self.is_shown.get() && self.does().is_none();
        let is_called = is_wanted || is_over || self.turns.has_notice.get();
        if is_called || self.turns.pins.wants_the_host(&self.pins.borrow()) {
            return Poll::Ready(());
        }
        self.turns.host.register(cx.waker());
        Poll::Pending
    }

    /// Joins the shell and the command. It is called after each key, with each tick, and when it was called for.
    pub fn look<A: App>(&self, shell: &mut Shell<A>) {
        let turns = self.turns;
        if turns.has_notice.take() {
            shell.tell_typed();
        }
        match turns.turn.get() {
            Turn::Wanted(effect, needs) => {
                self.loan.take();
                let answer = match self.runners.lend(needs) {
                    Err(InUse::ByJob(number)) => {
                        turns.holder.set(Text::of(shell.name_of(number).unwrap_or("another job")));
                        Err(Refused::ByJob)
                    }
                    Err(InUse::ByService) => Err(Refused::ByService),
                    Ok(loan) => shell.terminal(Some(effect)).map(|()| loan).map_err(Refused::Now),
                };
                turns.turn.set(match answer {
                    Ok(loan) => {
                        self.loan.replace(Some(loan));
                        turns.permit.set(shell.permit_terminal());
                        Turn::Given(effect)
                    }
                    Err(why) => Turn::Refused(why),
                });
                turns.command.wake();
            }
            Turn::Over => {
                self.loan.take();
                turns.turn.set(Turn::Free);
            }
            Turn::Given(_) | Turn::Free | Turn::Refused(_) | Turn::Stopped => {}
        }
        pins::look(turns, self.runners, &mut self.pins.borrow_mut(), shell);
        self.show(shell);
    }

    /// The strongest thing that goes on, by the command or on the pins.
    fn does(&self) -> Option<Effect> {
        let given = if let Turn::Given(effect) = self.turns.turn.get() { Some(effect) } else { None };
        given.max(self.turns.pins.effect())
    }

    /// Says what goes on for all of them at once, and hears whether it may go on.
    fn show<A: App>(&self, shell: &mut Shell<A>) {
        let turns = self.turns;
        let does = self.does();
        if does.is_none() && !self.is_shown.replace(false) {
            return;
        }
        self.is_shown.set(does.is_some());
        if let Err(why) = shell.terminal(does) {
            turns.pins.stop(why);
            if let Turn::Given(_) = turns.turn.get() {
                turns.turn.set(Turn::Stopped);
                turns.job.wake();
            }
            turns.is_news.set(true);
            turns.back.wake();
        }
    }
}
