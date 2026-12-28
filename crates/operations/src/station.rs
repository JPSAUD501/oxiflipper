// SPDX-License-Identifier: GPL-3.0-only

use core::cell::{Cell, RefCell};
use core::future::{Future, poll_fn};
use core::task::{Context, Poll, Waker};

use oxiflipper_app::{InUse, Job, Loan, Needs, News, Progress, Runner, Runners, Running, Why};
use oxiflipper_area_nfc::line::Line;
use oxiflipper_chat::Chat;
use oxiflipper_console::Effect;
use oxiflipper_design::Text;
use oxiflipper_ports::{Clock, Stop, Tone, WakerSlot};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{App, Ending, Permit, Shell};

use crate::{
    Found, Settings, Talk, Work,
    nfc::Nfc,
    pins::{self, Board, Loans},
};

/// How many things that a job found wait for the command.
const FACTS: usize = 6;

/// A work, and what lets it do more than listen.
pub(crate) struct Order {
    work: Work,
    permit: Option<Permit>,
}

/// Why a command does not get what it needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Refused {
    /// A job of the device has it. [`Station::holder`] has its name.
    ByJob,
    /// Something that goes on by itself has it.
    ByService,
    /// The person has a card there that is saved nowhere, and it would be gone.
    Unsaved,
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

/// What a job told.
#[allow(clippy::large_enum_variant, reason = "it is looked at at once, and there is no heap for it")]
pub(crate) enum Came {
    Fact(Found),
    Progress(Progress),
    Over(Ending),
}

/// Where the three meet who carry out a command:
///
/// - the command, which asks for what it needs and says what is to be done;
/// - the [`Host`], which has the shell of the device, and knows what the person does and who has the radio;
/// - who works, which has the drivers, and gets each job from [`Station::next`].
///
/// It lives in a `static` of the firmware, and there is one, because one command runs at a time.
pub struct Station {
    jobs: Runner<Order, Found, FACTS>,
    /// Of the last job.
    number: Cell<u32>,
    /// Whether that one is not over yet.
    goes_on: Cell<bool>,
    /// How it ended, until that is told.
    ending: Cell<Option<Ending>>,
    /// Why a job failed where the command has no word for it.
    failure: Cell<Option<ProblemCode>>,
    turn: Cell<Turn>,
    /// The job of the device that had what the last command wanted.
    holder: Cell<Text<32>>,
    /// Back was pressed, and whoever has the command line did not hear it yet.
    is_news: Cell<bool>,
    permit: Cell<Option<Permit>>,
    settings: Cell<Settings>,
    pub(crate) chat: Chat,
    pub(crate) line: Line,
    /// The command is over, and what it left on is for the next one.
    is_kept: Cell<bool>,
    /// Something came that the person did not see yet.
    has_notice: Cell<bool>,
    pub(crate) pins: Board,
    /// Whoever waits for the turn, on both sides.
    command: WakerSlot,
    host: WakerSlot,
    back: WakerSlot,
}

impl Default for Station {
    fn default() -> Self {
        Self::new()
    }
}

impl Station {
    pub fn new() -> Self {
        Self {
            jobs: Runner::new(),
            number: Cell::new(0),
            goes_on: Cell::new(false),
            ending: Cell::new(None),
            failure: Cell::new(None),
            turn: Cell::new(Turn::Free),
            holder: Cell::new(Text::default()),
            is_news: Cell::new(false),
            permit: Cell::new(None),
            settings: Cell::new(Settings::default()),
            chat: Chat::new(),
            line: Line::new(),
            is_kept: Cell::new(false),
            has_notice: Cell::new(false),
            pins: Board::new(),
            command: WakerSlot::new(),
            host: WakerSlot::new(),
            back: WakerSlot::new(),
        }
    }

    /// What the person chose, each time that it changes.
    pub fn know(&self, settings: Settings) {
        self.settings.set(settings);
    }

    pub(crate) fn settings(&self) -> Settings {
        self.settings.get()
    }

    /// Waits until the person presses Back while a command has something. Its job is stopped already. Whoever has the
    /// command line drops what it waits for and calls `stop` of the console. It is told once.
    pub async fn back(&self) {
        poll_fn(|cx| {
            if self.is_news.take() {
                return Poll::Ready(());
            }
            self.back.register(cx.waker());
            Poll::Pending
        })
        .await;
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

    /// Waits for the device to say yes.
    pub(crate) async fn begin(&self, effect: Effect, needs: Needs) -> Result<(), Refused> {
        self.failure.set(None);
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

    /// Ends what goes on, and gives back what the command had. It can be dropped, and then it is called again.
    pub(crate) async fn end(&self) {
        self.finish().await;
        self.line.clear();
        self.is_kept.set(false);
        self.failure.set(None);
        self.is_news.set(false);
        self.permit.set(None);
        if self.turn.get() != Turn::Free {
            self.set(Turn::Over);
        }
    }

    /// The command is over, and its job goes on until the next one, which gets it or ends it.
    pub(crate) fn keep(&self) {
        self.is_kept.set(self.goes_on());
    }

    /// Whether the last command left something on, which the next one has from now on.
    pub(crate) fn take_kept(&self) -> bool {
        self.is_kept.take() && self.goes_on() && matches!(self.turn.get(), Turn::Given(_))
    }

    fn set(&self, turn: Turn) {
        self.turn.set(turn);
        self.host.wake();
    }

    /// Hands a work to whoever works. The one before it has to be over.
    pub(crate) fn start(&self, work: impl Into<Work>) {
        let work = work.into();
        let effect = work.effect();
        self.start_as(work, effect);
    }

    /// The same, for a work that does more here than its area says.
    pub(crate) fn start_as(&self, work: impl Into<Work>, effect: Effect) {
        let work = work.into();
        let permit = if effect > Effect::Listens { self.permit.take() } else { None };
        let job = Job {
            number: self.number.get().wrapping_add(1),
            effect,
            needs: Needs::NOTHING,
            work: Order { work, permit },
        };
        let number = job.number;
        if self.jobs.start(job).is_ok() {
            self.number.set(number);
            self.goes_on.set(true);
            self.ending.set(None);
        } else {
            debug_assert!(false, "two jobs at once");
        }
    }

    pub(crate) fn goes_on(&self) -> bool {
        self.goes_on.get()
    }

    /// Tells the job to stop. [`Station::end`] waits for that.
    pub(crate) fn stop(&self) {
        self.jobs.stop(self.number.get(), Why::Person);
    }

    /// How the job ends. What else it tells is let go of.
    pub(crate) async fn over(&self) -> Ending {
        loop {
            if let Came::Over(ending) = self.news().await {
                return ending;
            }
        }
    }

    /// Stops the job, and waits until all that it had is free.
    pub(crate) async fn finish(&self) {
        self.stop();
        while self.goes_on() {
            self.news().await;
        }
    }

    fn poll_news(&self, cx: &mut Context<'_>) -> Poll<Came> {
        loop {
            if !self.goes_on() {
                return Poll::Ready(Came::Over(Ending::Done));
            }
            return match self.jobs.poll_news(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready((_, News::Fact(Found::Over(ending)))) => {
                    self.ending.set(Some(ending));
                    continue;
                }
                Poll::Ready((_, News::Fact(fact))) => Poll::Ready(Came::Fact(fact)),
                Poll::Ready((_, News::Progress(progress))) => Poll::Ready(Came::Progress(progress)),
                Poll::Ready((_, News::Ended(_))) => {
                    self.goes_on.set(false);
                    Poll::Ready(Came::Over(self.ending.take().unwrap_or(Ending::Stopped)))
                }
            };
        }
    }

    pub(crate) async fn news(&self) -> Came {
        poll_fn(|cx| self.poll_news(cx)).await
    }

    /// What came until now, for a command that looks again soon. Without a job there is nothing.
    pub(crate) fn look(&self) -> Option<Came> {
        if !self.goes_on() {
            return None;
        }
        match self.poll_news(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(came) => Some(came),
            Poll::Pending => None,
        }
    }

    /// The command has no word for why its job ended, so it is said after what it says.
    pub(crate) fn failed(&self, ending: Ending) {
        if let Ending::Failed(code) = ending {
            self.failure.set(Some(code));
        }
    }

    /// Lets go of what a job says that nobody asked for, so that it does not wait.
    pub(crate) fn pass_over(&self) {
        while let Some(came) = self.look() {
            if let Came::Over(ending) = came {
                self.failed(ending);
            }
        }
    }

    pub(crate) fn take_failure(&self) -> Option<ProblemCode> {
        self.failure.take()
    }

    /// Waits for the next thing to do. One task takes them, and it can be the one that does the jobs of the screens,
    /// because a command never has what one of those needs.
    pub async fn next(&self) -> Due<'_> {
        let (running, Order { work, permit }) = self.jobs.next().await;
        let duty = Duty { station: self, running, permit };
        match work {
            Work::Infrared(work) => Due::Infrared(Doing { work, duty }),
            Work::Rfid(work) => Due::Rfid(Doing { work, duty }),
            Work::Ibutton(work) => Due::Ibutton(Doing { work, duty }),
            Work::Subghz(work) => Due::Subghz(Doing { work, duty }),
            Work::Talk(work) => Due::Talk(Doing { work, duty }),
            Work::Tone(work) => Due::Tone(Doing { work, duty }),
            Work::Pins(work) => Due::Pins(Doing { work, duty }),
            Work::Nfc(work) => Due::Nfc(Doing { work, duty }),
        }
    }
}

/// What is to be done, by the area whose ports it takes.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Due<'s> {
    Infrared(Doing<'s, oxiflipper_area_infrared::Work>),
    Rfid(Doing<'s, oxiflipper_area_rfid::Work>),
    Ibutton(Doing<'s, oxiflipper_area_ibutton::Work>),
    Subghz(Doing<'s, oxiflipper_area_subghz::Work>),
    Talk(Doing<'s, Talk>),
    Tone(Doing<'s, Tone>),
    Pins(Doing<'s, oxiflipper_area_pins::Work>),
    Nfc(Doing<'s, Nfc>),
}

/// A work that began. When it is dropped it is over, and until then it needs the drivers.
pub struct Doing<'s, W> {
    pub work: W,
    duty: Duty<'s>,
}

struct Duty<'s> {
    station: &'s Station,
    running: Running<'s, Order, Found, FACTS>,
    permit: Option<Permit>,
}

impl Drop for Duty<'_> {
    /// The person said yes to the command, which may need more than one job. Whoever ends it hears that this one is over
    /// only after this, so no yes is left behind.
    fn drop(&mut self) {
        if let Some(permit) = self.permit.take() {
            self.station.permit.set(Some(permit));
        }
    }
}

impl<W> Doing<'_, W> {
    /// For the ports that send.
    pub fn stop(&self) -> &Stop {
        self.duty.running.stop()
    }

    /// There is none for what only reads or listens. Without it no port that sends or writes is lent.
    pub fn permit(&self) -> Option<&Permit> {
        self.duty.permit.as_ref()
    }

    pub(crate) fn station(&self) -> &Station {
        self.duty.station
    }

    pub(crate) fn line(&self) -> &Line {
        &self.duty.station.line
    }

    pub(crate) fn tell<F: Into<Found>>(&self) -> oxiflipper_app::Tell<'_, F> {
        self.duty.running.tell()
    }

    /// Does it to its end, and tells how that was.
    pub(crate) async fn go<J: Future<Output = Ending>>(&self, clock: &dyn Clock, job: impl FnOnce() -> J) {
        let ending = self.duty.running.run(clock, job).await.unwrap_or(Ending::Stopped);
        // When it was told to stop nobody may look at what is left, but the end of the job is told in any case.
        if ending != Ending::Stopped {
            self.duty.running.run(clock, async || self.tell::<Found>().fact(Found::Over(ending)).await).await;
        }
    }
}

/// The side of the device: it lends the radio, shows that a command acts, and hears Back.
pub struct Host<'r, W, F, const FACTS_OF: usize, const SIDES: usize> {
    station: &'r Station,
    runners: &'r Runners<W, F, FACTS_OF, SIDES>,
    loan: RefCell<Option<Loan<'r>>>,
    /// Of the pins that somebody has.
    pins: RefCell<Loans<'r>>,
    /// The display shows that a command does something.
    is_shown: Cell<bool>,
}

impl<'r, W, F, const FACTS_OF: usize, const SIDES: usize> Host<'r, W, F, FACTS_OF, SIDES> {
    /// `runners` has the jobs of the screens.
    pub const fn new(station: &'r Station, runners: &'r Runners<W, F, FACTS_OF, SIDES>) -> Self {
        Self {
            station,
            runners,
            loan: RefCell::new(None),
            pins: RefCell::new([const { None }; _]),
            is_shown: Cell::new(false),
        }
    }

    /// Ready when a command wants something or gives something back, for whoever sleeps between two keys.
    pub fn poll_called(&self, cx: &mut Context<'_>) -> Poll<()> {
        let is_wanted = matches!(self.station.turn.get(), Turn::Wanted(..) | Turn::Over);
        let is_over = self.is_shown.get() && self.does().is_none();
        let is_called = is_wanted || is_over || self.station.has_notice.get();
        if is_called || self.station.pins.wants_the_host(&self.pins.borrow()) {
            return Poll::Ready(());
        }
        self.station.host.register(cx.waker());
        Poll::Pending
    }

    /// Joins the shell and the command. It is called after each key, with each tick, and when it was called for.
    pub fn look<A: App>(&self, shell: &mut Shell<A>) {
        let station = self.station;
        if station.has_notice.take() {
            shell.tell_typed();
        }
        match station.turn.get() {
            Turn::Wanted(effect, needs) => {
                self.loan.take();
                // The memory for a card is there once, for the screens and for the commands.
                let is_in_the_way = needs == Needs::NFC && shell.has_unsaved("nfc");
                let answer = match self.runners.lend(needs) {
                    _ if is_in_the_way => Err(Refused::Unsaved),
                    Err(InUse::ByJob(number)) => {
                        station.holder.set(Text::of(shell.name_of(number).unwrap_or("another job")));
                        Err(Refused::ByJob)
                    }
                    Err(InUse::ByService) => Err(Refused::ByService),
                    Ok(loan) => shell.terminal(Some(effect)).map(|()| loan).map_err(Refused::Now),
                };
                station.turn.set(match answer {
                    Ok(loan) => {
                        self.loan.replace(Some(loan));
                        station.permit.set(shell.permit_terminal());
                        Turn::Given(effect)
                    }
                    Err(why) => Turn::Refused(why),
                });
                station.command.wake();
            }
            Turn::Over => {
                self.loan.take();
                station.turn.set(Turn::Free);
            }
            Turn::Given(_) | Turn::Free | Turn::Refused(_) | Turn::Stopped => {}
        }
        pins::look(station, self.runners, &mut self.pins.borrow_mut(), shell);
        self.show(shell);
    }

    /// The strongest thing that goes on, by the command or on the pins.
    fn does(&self) -> Option<Effect> {
        let given = if let Turn::Given(effect) = self.station.turn.get() { Some(effect) } else { None };
        given.max(self.station.pins.effect())
    }

    /// Says what goes on for all of them at once, and hears whether it may go on.
    fn show<A: App>(&self, shell: &mut Shell<A>) {
        let station = self.station;
        let does = self.does();
        if does.is_none() && !self.is_shown.replace(false) {
            return;
        }
        self.is_shown.set(does.is_some());
        if let Err(why) = shell.terminal(does) {
            station.pins.stop(why);
            if let Turn::Given(_) = station.turn.get() {
                station.stop();
                station.turn.set(Turn::Stopped);
            }
            station.is_news.set(true);
            station.back.wake();
        }
    }
}
