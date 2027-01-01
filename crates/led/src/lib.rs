// SPDX-License-Identifier: GPL-3.0-only

//! The apps that a program leads with the old messages, as Flipper's phone app and qFlipper do: it starts one by name,
//! names a file, presses its buttons and closes it. Here each of these is something that an area does already: which
//! ones is in `names.rs`.
//!
//! The link says who may, and the shell shows it and lets it begin. This only knows what comes after what. Whoever has
//! both gives it every such message, asks it for the next work in the place of [`Shell::order`], and tells it how far
//! the jobs are:
//!
//! ```text
//! Order::Do       ->  Step::of  ->  led.hear
//! Order::LeaveApp ->  led.leave
//! after all of it ->  led.order  ->  shell.whole  ->  do the work  ->  shell.tell, link.end  ->  led.told
//! ```

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::Line;
use oxiflipper_link::{End, Link, NotSaid, Ticket};
use oxiflipper_protocol::{
    Written,
    app::{AppState, LockStatusResponse},
    oxi::{Operation, ProblemCode, Request, SignalSend, TagUse},
    pb::{CommandStatus, SaidMainContent},
};
use oxiflipper_ui::{App, Ending, Order, Place, Shell, Work as _};

mod fault;
mod names;
mod step;

use fault::Fault;
use names::Kind;
pub use step::Step;
use step::{Asked, Button, Opens};

/// How long something waits for the job before it to end, in milliseconds. A screen that comes back may read its file
/// again, which takes a moment.
const WAIT: u64 = 2_000;
/// Each connection has one message at a time that is not answered. The one that starts an app hears that it did, too.
const MOST_OWED: usize = 8;

/// The app that is led now, and what its program still has to hear.
pub struct Led {
    app: Option<Running>,
    /// What went wrong last. Every message takes it away, but for the one that asks for it.
    fault: Fault,
    owed: [Option<Owed>; MOST_OWED],
}

struct Running {
    start: Ticket,
    area: &'static str,
    kind: Kind,
    /// The file that is loaded, or on its way.
    path: Line,
    /// Where the screen of that file is.
    place: Option<Place>,
    does: Does,
}

enum Does {
    /// It waits for a file.
    Nothing,
    /// The area reads the file.
    Opens { ticket: Ticket, since: u64, job: Option<u32> },
    /// It waits for a button. `is_used` is whether there was one already.
    Has { is_used: bool },
    /// This begins as soon as the job before it is over.
    Waits { ticket: Ticket, since: u64, act: Act },
    /// There is no ticket where it was answered.
    Acts { ticket: Option<Ticket>, job: u32, how: How },
    /// A button is down, and what it sent is over already.
    Held { fault: Option<Fault> },
    /// The button is up, and the last code goes out.
    LetsGo { ticket: Ticket, job: u32 },
    /// It closes once this job is over.
    Closes { job: Option<u32> },
}

impl Does {
    const fn job(&self) -> Option<u32> {
        match self {
            Self::Opens { job, .. } | Self::Closes { job } => *job,
            Self::Acts { job, .. } | Self::LetsGo { job, .. } => Some(*job),
            Self::Nothing | Self::Has { .. } | Self::Waits { .. } | Self::Held { .. } => None,
        }
    }

    const fn ticket(&self) -> Option<Ticket> {
        match self {
            Self::Opens { ticket, .. } | Self::Waits { ticket, .. } | Self::LetsGo { ticket, .. } => Some(*ticket),
            Self::Acts { ticket, .. } => *ticket,
            Self::Nothing | Self::Has { .. } | Self::Held { .. } | Self::Closes { .. } => None,
        }
    }
}

struct Act {
    how: How,
    button: Button,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    /// The device is the card, until somebody ends it.
    Use,
    /// It sends until the button is let go.
    Hold,
    /// It sends once.
    Tap,
}

#[derive(Clone, Copy)]
enum Owed {
    Status(Ticket, CommandStatus),
    IsBusy(Ticket, bool),
    Fault(Ticket, Fault),
    Started(Ticket),
}

impl Default for Led {
    fn default() -> Self {
        Self::new()
    }
}

impl Led {
    pub const fn new() -> Self {
        Self { app: None, fault: Fault::NONE, owed: [None; MOST_OWED] }
    }

    /// Does what a program asked for, and answers it now or once it is known what came of it. `now` is as in
    /// [`Link::next`].
    pub fn hear<A: App, const N: usize>(
        &mut self,
        ticket: Ticket,
        step: Step,
        now: u64,
        link: &mut Link<N>,
        shell: &mut Shell<A>,
    ) {
        if let Asked::Error = step.0 {
            self.owe(Owed::Fault(ticket, self.fault));
            return self.say(link);
        }
        self.fault = Fault::NONE;
        let status = match step.0 {
            Asked::Status => {
                self.owe(Owed::IsBusy(ticket, self.app.is_some() || shell.may_begin().is_err()));
                None
            }
            Asked::Start(app, opens) => Some(self.start(ticket, app, opens, shell)),
            step => self.lead(ticket, step, now, shell),
        };
        if let Some(status) = status {
            self.owe(Owed::Status(ticket, status));
            if status == CommandStatus::Ok && self.app.as_ref().is_some_and(|app| app.start == ticket) {
                self.owe(Owed::Started(ticket));
            }
        }
        self.say(link);
    }

    fn start<A: App>(
        &mut self,
        ticket: Ticket,
        app: Option<&'static names::App>,
        opens: Opens,
        shell: &mut Shell<A>,
    ) -> CommandStatus {
        if self.app.is_some() {
            return CommandStatus::ErrorAppSystemLocked;
        }
        let Some(app) = app.filter(|app| shell.app().has(app.area)) else {
            return CommandStatus::ErrorInvalidParameters;
        };
        let path = match opens {
            Opens::Led => {
                let Some(kind) = app.leads else { return CommandStatus::ErrorAppCantStart };
                if shell.may_begin().is_err() {
                    return CommandStatus::ErrorAppSystemLocked;
                }
                shell.acts();
                let does = Does::Nothing;
                self.app =
                    Some(Running { start: ticket, area: app.area, kind, path: Line::default(), place: None, does });
                return CommandStatus::Ok;
            }
            Opens::Itself => None,
            Opens::File(None) => return CommandStatus::ErrorInvalidParameters,
            Opens::File(path) => path,
        };
        match shell.open(app.area, path.as_ref().map(Line::as_str)) {
            Ok(()) => CommandStatus::Ok,
            Err(ProblemCode::NotFound | ProblemCode::Invalid | ProblemCode::TooLong | ProblemCode::Unsupported) => {
                CommandStatus::ErrorInvalidParameters
            }
            Err(_) => CommandStatus::ErrorAppSystemLocked,
        }
    }

    /// The link only lets the program through that leads the app. There is no status where the answer comes later.
    fn lead<A: App>(&mut self, ticket: Ticket, step: Asked, now: u64, shell: &mut Shell<A>) -> Option<CommandStatus> {
        const OK: Option<CommandStatus> = Some(CommandStatus::Ok);
        const REFUSED: Option<CommandStatus> = Some(CommandStatus::ErrorAppCmdError);
        let Some(app) = self.app.as_mut().filter(|app| !matches!(app.does, Does::Closes { .. })) else {
            return Some(CommandStatus::ErrorAppNotRunning);
        };
        let is_signal = app.kind == Kind::Signal;
        let act = |how, button| Does::Waits { ticket, since: now, act: Act { how, button } };
        match (step, &app.does) {
            (Asked::Exit, _) => {
                self.leave_app(shell);
                return OK;
            }
            (Asked::Load(path), Does::Nothing) => return self.load(ticket, path, now, shell),
            // Upstream takes a signal's file again once the one before it was sent.
            (Asked::Load(path), Does::Has { is_used: true }) if is_signal => {
                return self.load(ticket, path, now, shell);
            }
            (Asked::Press(_), Does::Has { .. }) if is_signal => app.does = act(How::Hold, Button::default()),
            (Asked::Tap(_), Does::Has { .. }) if is_signal => app.does = act(How::Tap, Button::default()),
            (Asked::Press(Some(button)), Does::Has { .. }) => app.does = act(How::Hold, button),
            (Asked::Tap(Some(button)), Does::Has { .. }) => app.does = act(How::Tap, button),
            (Asked::Release, &Does::Acts { job, how: How::Hold, .. }) => {
                shell.stop(job);
                app.does = Does::LetsGo { ticket, job };
            }
            // Upstream has one message for both ways of a signal, so either ends the other.
            (Asked::Release | Asked::Tap(_), &Does::Acts { job, how: How::Hold | How::Tap, .. }) if is_signal => {
                shell.stop(job);
                app.does = Does::LetsGo { ticket, job };
            }
            (Asked::Release, &Does::Held { fault }) => {
                app.does = Does::Has { is_used: true };
                self.fault = fault.unwrap_or(Fault::NONE);
                return if fault.is_none() { OK } else { REFUSED };
            }
            _ => return REFUSED,
        }
        None
    }

    fn load<A: App>(
        &mut self,
        ticket: Ticket,
        path: Option<Line>,
        now: u64,
        shell: &mut Shell<A>,
    ) -> Option<CommandStatus> {
        let app = self.app.as_mut()?;
        app.does = Does::Nothing;
        if let Some(before) = app.place.take() {
            shell.close(before);
        }
        let opened = path.ok_or(ProblemCode::TooLong).and_then(|path| {
            shell.open(app.area, Some(path.as_str()))?;
            Ok(path)
        });
        match opened {
            Ok(path) => {
                (app.path, app.place) = (path, Some(shell.app().place()));
                app.does = Does::Opens { ticket, since: now, job: None };
                None
            }
            Err(code) => {
                self.fault = Fault::loading(app.kind, code);
                Some(CommandStatus::ErrorAppCmdError)
            }
        }
    }

    /// Nobody leads the app any more: see [`oxiflipper_link::Order::LeaveApp`].
    pub fn leave<A: App, const N: usize>(&mut self, link: &mut Link<N>, shell: &mut Shell<A>) {
        self.leave_app(shell);
        self.say(link);
    }

    fn leave_app<A: App>(&mut self, shell: &mut Shell<A>) {
        let Some(app) = &mut self.app else { return };
        let ticket = app.does.ticket();
        app.does = Does::Closes { job: app.does.job() };
        // What went on there is not wanted any more once its screen is gone.
        if let Some(place) = app.place.take() {
            shell.close(place);
        }
        if let Some(ticket) = ticket {
            self.owe(Owed::Status(ticket, CommandStatus::ErrorAppCmdError));
        }
    }

    /// What to begin now, as [`Shell::order`] says it, and what the program asked the app for. Its jobs get their numbers
    /// from the link here. Ask as often as that one says, and after room to send came.
    pub fn order<A: App, const N: usize>(
        &mut self,
        now: u64,
        link: &mut Link<N>,
        shell: &mut Shell<A>,
    ) -> Option<Order<A::Work>> {
        self.look(now, shell);
        let order = match self.begin(now, link, shell) {
            Some(order) => Some(order),
            None => shell.order(|work| link.begin(work.name(), work.effect()).ok()),
        };
        if let Some(order) = &order
            && let Some(Running { place, does: Does::Opens { job: job @ None, .. }, .. }) = &mut self.app
            && *place == Some(order.place)
        {
            *job = Some(order.number);
        }
        self.say(link);
        order
    }

    /// The person may have left the screen of the app, which closes it.
    fn look<A: App>(&mut self, now: u64, shell: &mut Shell<A>) {
        let Some(app) = &self.app else { return };
        let is_there = app.place.is_none_or(|place| shell.is_open(place));
        match app.does {
            // It may be the screen of a file that did not open.
            Does::Nothing | Does::Closes { .. } => {}
            _ if !is_there => self.leave_app(shell),
            Does::Opens { since, job: None, .. } if now.saturating_sub(since) >= WAIT => {
                self.fail(Does::Nothing, Fault::NONE);
            }
            _ => {}
        }
    }

    /// Begins what waits for the job before it.
    fn begin<A: App, const N: usize>(
        &mut self,
        now: u64,
        link: &mut Link<N>,
        shell: &mut Shell<A>,
    ) -> Option<Order<A::Work>> {
        let app = self.app.as_mut()?;
        let Does::Waits { ticket, since, act: Act { how, button } } = &app.does else { return None };
        let (ticket, how) = (*ticket, *how);
        let path = app.path.as_str();
        let send = SignalSend { path, button: button.as_str(), is_held: how == How::Hold, ..SignalSend::default() };
        let (operation, longest, request) = match how {
            // A card is there for as long as the program wants, as with 0 seconds.
            How::Use => (Operation::TagUse, None, Request::TagUse(TagUse { path, ..TagUse::default() })),
            How::Hold | How::Tap => {
                (Operation::SignalSend, Operation::SignalSend.longest_ms(), Request::SignalSend(send))
            }
        };
        let begun = match link.begin_for_app(app.start, operation, longest) {
            Err(ProblemCode::Busy) if now.saturating_sub(*since) < WAIT => return None,
            Err(code) => Err(code),
            Ok(job) => shell.ask(job, &request, None).inspect_err(|code| {
                link.end(job, End::Failed(*code), Written::default());
            }),
        };
        let kind = app.kind;
        match begun {
            Ok(order) => {
                let is_card = how == How::Use;
                app.does = Does::Acts { ticket: (!is_card).then_some(ticket), job: order.number, how };
                if is_card {
                    app.place = Some(order.place);
                    self.owe(Owed::Status(ticket, CommandStatus::Ok));
                }
                return Some(order);
            }
            Err(code) if how == How::Use => self.fail(Does::Nothing, Fault::loading(kind, code)),
            Err(code) => self.fail(Does::Has { is_used: true }, Fault::sending(kind, code)),
        }
        None
    }

    /// What the program waits for did not come to be.
    fn fail(&mut self, does: Does, fault: Fault) {
        let Some(app) = &mut self.app else { return };
        let ticket = app.does.ticket();
        (app.does, self.fault) = (does, fault);
        if let Some(ticket) = ticket {
            self.owe(Owed::Status(ticket, CommandStatus::ErrorAppCmdError));
        }
    }

    /// A job said something, or ended like this. It is told of all of them, after the shell and the link were: what comes
    /// next needs the job to be over there.
    pub fn told<A: App, const N: usize>(
        &mut self,
        number: u32,
        ending: Option<Ending>,
        now: u64,
        link: &mut Link<N>,
        shell: &mut Shell<A>,
    ) {
        let Some(app) = self.app.as_mut().filter(|app| app.does.job() == Some(number)) else { return };
        let kind = app.kind;
        // Whoever stopped it leaves nothing wrong with the file.
        let failure = match ending {
            Some(Ending::Failed(code)) => Some(code),
            Some(Ending::Stopped) => Some(ProblemCode::Stopped),
            None | Some(Ending::Done) => None,
        };
        match (&mut app.does, ending) {
            (&mut Does::Opens { ticket, .. }, Some(Ending::Done)) if kind == Kind::Card => {
                // It is the card at once, in the place of the screen that says what is in the file.
                app.does = Does::Waits { ticket, since: now, act: Act { how: How::Use, button: Button::default() } };
            }
            (&mut Does::Opens { ticket, .. }, Some(Ending::Done)) => {
                app.does = Does::Has { is_used: false };
                app.place = Some(shell.keep());
                self.owe(Owed::Status(ticket, CommandStatus::Ok));
            }
            (Does::Opens { .. }, Some(_)) => {
                self.fail(Does::Nothing, failure.map_or(Fault::NONE, |code| Fault::loading(kind, code)));
            }
            (Does::Acts { how: How::Use, .. }, None) => {}
            // A remote that sends once is answered at its end, so that the next message finds nothing in the way.
            (Does::Acts { how: How::Tap, .. }, None) if kind == Kind::Remote => {}
            (Does::Acts { ticket, .. }, None) => {
                if let Some(ticket) = ticket.take() {
                    self.owe(Owed::Status(ticket, CommandStatus::Ok));
                }
            }
            (Does::Acts { how: How::Use, .. }, Some(_)) => {
                app.does = Does::Closes { job: None };
                // What says why it failed stays to be read.
                if matches!(ending, Some(Ending::Failed(_))) {
                    app.place = None;
                }
                self.fault = failure.map_or(Fault::NONE, |code| Fault::loading(kind, code));
                self.leave_app(shell);
            }
            (&mut Does::Acts { ticket, how, .. }, Some(_)) => {
                match (ticket, failure.map(|code| Fault::sending(kind, code))) {
                    (Some(_), Some(fault)) => self.fail(Does::Has { is_used: true }, fault),
                    (ticket, fault) => {
                        let is_down = how == How::Hold;
                        app.does = if is_down { Does::Held { fault } } else { Does::Has { is_used: true } };
                        if let Some(ticket) = ticket {
                            self.owe(Owed::Status(ticket, CommandStatus::Ok));
                        }
                    }
                }
            }
            (&mut Does::LetsGo { ticket, .. }, Some(_)) => {
                app.does = Does::Has { is_used: true };
                self.owe(Owed::Status(ticket, CommandStatus::Ok));
            }
            (Does::Closes { job }, Some(_)) => *job = None,
            _ => {}
        }
        self.say(link);
    }

    fn owe(&mut self, owed: Owed) {
        let place = self.owed.iter_mut().find(|place| place.is_none());
        debug_assert!(place.is_some(), "more messages wait for an answer than there are connections");
        if let Some(place) = place {
            *place = Some(owed);
        }
    }

    /// Says what there is room for, in its order. That the app closed comes last.
    fn say<const N: usize>(&mut self, link: &mut Link<N>) {
        while let Some(owed) = self.owed[0] {
            let said = match owed {
                Owed::Status(ticket, status) => link.say(ticket, status, SaidMainContent::Empty, false),
                Owed::IsBusy(ticket, locked) => {
                    let content = SaidMainContent::AppLockStatusResponse(LockStatusResponse { locked });
                    link.say(ticket, CommandStatus::Ok, content, false)
                }
                Owed::Fault(ticket, fault) => {
                    let content = SaidMainContent::AppGetErrorResponse(fault.message());
                    link.say(ticket, CommandStatus::Ok, content, false)
                }
                Owed::Started(start) => link.app_is(start, AppState::AppStarted),
            };
            // One whose program is gone has nobody that waits for it.
            if said == Err(NotSaid::Full) {
                return;
            }
            self.owed[0] = None;
            self.owed.rotate_left(1);
        }
        if let Some(Running { start, does: Does::Closes { job: None }, .. }) = self.app
            && link.app_is(start, AppState::AppClosed) != Err(NotSaid::Full)
        {
            self.app = None;
        }
    }
}
