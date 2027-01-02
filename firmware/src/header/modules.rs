// SPDX-License-Identifier: GPL-3.0-only

//! What the serial ports do while no job has them: each waits for an expansion module, writes the log, or rests. It lets go
//! of its pins for whoever asks for them, but for a module that is there. The person's settings say what a port does.
//!
//! Waiting costs nothing. The port is off, and only the falling edge of a module that calls wakes the chip.

use core::{
    cell::Cell,
    future::{Future, poll_fn},
    ops::Range,
    pin::pin,
    task::{Context, Poll, ready},
};

use embassy_stm32::gpio::Pull;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Duration, Instant};
use oxiflipper_expansion::{End, Host, NoSession, Order, Port as ModulePort, PortUse, Power};
use oxiflipper_header::{Line, Unfit};
use oxiflipper_ports::{Connected, Holder, ModuleEnd, Taken};
use oxiflipper_services::{
    Text,
    log::{LONGEST, Level, Read, Reader},
};

use super::{
    Header, Loose,
    edges::{self, Edges},
    five_volts::{Feed, fault},
    owner::{self, Ask, Loan, Parts, Wish},
    serial::{Came, Closed, Port, Ways, Which, Wiring},
};
use crate::{
    arena::Movable,
    log,
    shared::{Shared, Supply},
    turns::{Turn, Turns},
};

/// What the person chose: where to look for modules, as whoever has the screens says, and where the log goes, which is kept
/// with the date and `main` says. Until then modules are where a new Flipper has them, on TX and RX.
#[derive(Clone, Copy, PartialEq)]
struct Settings {
    modules: Option<Which>,
    log: Option<(Which, Line)>,
}

static SETTINGS: CriticalSectionMutex<Cell<Settings>> =
    CriticalSectionMutex::new(Cell::new(Settings { modules: Some(Which::Usart), log: None }));

/// The settings are others.
static NEWS: [Signal<CriticalSectionRawMutex, ()>; 2] = [Signal::new(), Signal::new()];

fn tell_all() {
    for news in &NEWS {
        news.signal(());
    }
}

/// Where to look for modules, or nowhere. One that is connected elsewhere is let go. The same place again changes nothing.
pub fn listen(port: Option<Which>) {
    let is_new = SETTINGS.lock(|all| {
        let new = Settings { modules: port, ..all.get() };
        all.replace(new) != new
    });
    if is_new {
        tell_all();
    }
}

/// Where the log goes, or nowhere. A line that the port cannot do changes nothing.
pub fn log_to(place: Option<(Which, Line)>) -> Result<(), Unfit> {
    if let Some((port, line)) = place {
        port.fit(line)?;
    }
    SETTINGS.lock(|all| all.set(Settings { log: place, ..all.get() }));
    tell_all();
    Ok(())
}

/// How a module goes by in the table of who has what. It says no name of its own.
const MODULE: &str = "";

impl<'n> Ask<'n> {
    /// For who had these parts before, or wants them beside what the person sees: a module lets go of them, and another job
    /// does not.
    pub fn again(by: &'n str, parts: Parts) -> Result<Wish, Taken> {
        match Self::new(by, parts).lend() {
            Err(taken) if taken.by.as_str() == MODULE => Self::new(by, parts).taking_over(true).lend(),
            answer => answer,
        }
    }
}

/// The module that is there.
pub fn connected() -> Option<Connected> {
    PLUGGED.lock(|now| now.module.map(|(_, module)| module))
}

/// Who has the pins where the log has to go, when it is not the log. A module that is there has no name.
pub fn log_user() -> Option<Holder> {
    let (port, _) = SETTINGS.lock(|all| all.get().log)?;
    let user = owner::user(port.parts())?;
    let has_module = PLUGGED.lock(|now| now.module.is_some_and(|(place, _)| place == port));
    (has_module || user.as_str() != MODULE).then_some(user)
}

/// Why the last one is not there any more.
pub fn last_end() -> Option<ModuleEnd> {
    PLUGGED.lock(|now| now.last_end)
}

struct Plugged {
    module: Option<(Which, Connected)>,
    last_end: Option<ModuleEnd>,
}

static PLUGGED: CriticalSectionMutex<Plugged> = CriticalSectionMutex::new(Plugged { module: None, last_end: None });

/// The module on this port is gone, if there was one.
fn gone(port: Which, why: ModuleEnd) {
    PLUGGED.lock(|now| {
        if now.module.is_some_and(|(place, _)| place == port) {
            defmt::info!("the module is gone");
            *now = Plugged { module: None, last_end: Some(why) };
        }
    });
}

const fn seen(end: End) -> ModuleEnd {
    match end {
        End::Silent | End::Unconfirmed | End::SessionStuck => ModuleEnd::Quiet,
        End::Line | End::Damaged(_) | End::OutOfTurn | End::Refused => ModuleEnd::Garbled,
        End::SessionOver | End::PortTaken => ModuleEnd::LetGo,
    }
}

#[embassy_executor::task(name = "modules", pool_size = 2)]
pub async fn run(port: Which, shared: &'static Shared) {
    // From the oldest line on, for who chooses a port only now.
    let reader = log::reader_of_this_run();
    let mut watch = Watch { port, supply: &shared.supply, reader, listens: false, log: None, stage: Stage::Rests };
    watch.choose();
    poll_fn(|context| {
        watch.look(context);
        Poll::Pending
    })
    .await
}

/// One port. It is asked each time that something happened, and never waits itself.
struct Watch {
    port: Which,
    supply: &'static Turns<Supply>,
    reader: Reader,
    /// What the person chose, as of the last time that it changed.
    listens: bool,
    log: Option<Line>,
    stage: Stage,
}

/// What goes on at a port, which can be for as long as the module stays plugged in.
struct Jobs {
    serves: Movable<Served>,
    says: Movable<Says>,
}

/// Nothing goes on there any more when this is dropped.
struct InJobs(&'static Jobs);

impl InJobs {
    fn of(port: Which) -> Self {
        static JOBS: [Jobs; 2] = [const { Jobs { serves: Movable::new(), says: Movable::new() } }; 2];
        Self(&JOBS[port as usize])
    }
}

impl Drop for InJobs {
    fn drop(&mut self) {
        self.0.serves.end();
        self.0.says.end();
    }
}

enum Stage {
    /// Until there are other settings: nobody wants anything here, or the port does not open.
    Rests,
    Comes(Wish),
    Has(Has),
}

/// What it has while nobody else wants the pins. What takes more than to wait is in the arena, and only while it goes on.
/// All of it goes before the loan, and a module finds out because nobody answers.
struct Has {
    jobs: InJobs,
    line: Option<Listens>,
    /// When there may be memory again for the lines of the log, which wait there.
    later: Option<Instant>,
    /// Somebody was told that there is no memory for a module. It calls again and again, and nobody has to read that each
    /// time.
    was_told: bool,
    loan: Loan,
}

impl Watch {
    /// Begins anew with what the person chose.
    fn choose(&mut self) {
        self.stage = Stage::Rests;
        let now = SETTINGS.lock(|cell| cell.get());
        self.listens = now.modules == Some(self.port);
        self.log = now.log.filter(|(port, _)| *port == self.port).map(|(_, line)| line);
        if self.listens || self.log.is_some() {
            let parts = self.port.parts().and(Parts::line(if self.port == Which::Usart { 7 } else { 0 }));
            let wish = Ask::new(MODULE, parts).behind().asleep().lend();
            self.stage = wish.map_or(Stage::Rests, Stage::Comes);
        }
    }

    fn look(&mut self, context: &mut Context<'_>) {
        while pin!(NEWS[self.port as usize].wait()).poll(context).is_ready() {
            self.choose();
        }
        loop {
            let waker = Some(context.waker());
            match &mut self.stage {
                Stage::Rests => return,
                Stage::Comes(wish) => match wish.look(waker) {
                    Poll::Pending => return,
                    Poll::Ready(Err(_)) => self.choose(),
                    Poll::Ready(Ok(loan)) => {
                        let jobs = InJobs::of(self.port);
                        self.stage = Stage::Has(Has { jobs, line: None, later: None, was_told: false, loan });
                    }
                },
                Stage::Has(has) if has.loan.look(waker).is_ready() => self.choose(),
                Stage::Has(_) => match self.work(context) {
                    Poll::Pending => return,
                    Poll::Ready(Ok(())) => {}
                    Poll::Ready(Err(why)) => {
                        self.stage = Stage::Rests;
                        defmt::warn!("a serial port does not open: {}", defmt::Debug2Format(&why));
                    }
                },
            }
        }
    }

    /// Ready after each thing that came to its end.
    fn work(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Closed>> {
        /// Until there is memory again.
        const LATER: Duration = Duration::from_secs(1);

        let port = self.port;
        let Stage::Has(has) = &mut self.stage else { return Poll::Pending };
        let Jobs { serves, says } = has.jobs.0;
        if let Some(served) = &mut serves.open() {
            ready!(served.look(&has.loan, context))?;
        }
        serves.end();
        if let Some(says) = &mut says.open() {
            ready!(says.look(&has.loan, port, &mut self.reader, context))?;
        }
        says.end();
        if self.listens {
            ready!(listen_on(&mut has.line, &has.loan, port, context))?;
        }
        if let Some(line) = self.log
            && !pin!(log::more(&self.reader)).poll(context).is_pending()
        {
            ready!(until(has.later, context));
            let is_there = says.begin(|| Says { line, port: None });
            has.later = (!is_there).then(|| Instant::now() + LATER);
            return Poll::Ready(Ok(()));
        }
        if self.listens {
            ready!(pin!(CALLED.wait()).poll(context));
            let line = has.line.take();
            let is_there = serves.begin(|| Served::new(port, self.supply, line));
            if !is_there && !core::mem::replace(&mut has.was_told, true) {
                log::say!(Level::Warning, "modules", "no memory is left for the module that calls");
            }
            return Poll::Ready(Ok(()));
        }
        Poll::Pending
    }
}

/// The line that a module pulls down when it calls.
struct Listens {
    /// None until the pull had a moment for what is plugged in, because that is no call.
    edge: Option<edges::Line<'static>>,
    since: Instant,
    /// Its pull holds the line up.
    _wire: Loose<'static>,
}

/// The line fell while the port waited for a module.
static CALLED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Ready once a module that calls is heard.
fn listen_on(
    line: &mut Option<Listens>,
    header: &Header<'static>,
    port: Which,
    context: &Context<'_>,
) -> Poll<Result<(), Closed>> {
    const SETTLES: Duration = Duration::from_millis(1);
    let line = match line {
        Some(line) => line,
        none => {
            let mut wire = header.pin(port.hears_on())?;
            wire.hear(Pull::Up);
            none.insert(Listens { edge: None, since: Instant::now(), _wire: wire })
        }
    };
    if line.edge.is_none() {
        ready!(until(Some(line.since + SETTLES), context));
        CALLED.reset();
        line.edge = Some(edges::Line::new(header, port.hears_on(), Edges::Falling, |_, _| CALLED.signal(()))?);
    }
    Poll::Ready(Ok(()))
}

/// The lines of the log that are new. The port is on only meanwhile, so the chip can sleep between them.
struct Says {
    line: Line,
    /// There once something is on its way out.
    port: Option<Port<'static>>,
}

impl Says {
    /// Ready when all of them are out.
    fn look(
        &mut self,
        header: &Header<'static>,
        port: Which,
        reader: &mut Reader,
        context: &mut Context<'_>,
    ) -> Poll<Result<(), Closed>> {
        loop {
            if let Some(open) = &mut self.port {
                ready!(open.poll_out(context));
            }
            let mut room = [0; LONGEST];
            let Some(read) = log::read(reader, &mut room) else { return Poll::Ready(Ok(())) };
            // The line, and what upstream puts around it.
            let text = match read {
                Read::Line(line) => Text::<{ LONGEST + 48 }>::from_format(format_args!("{line}")),
                Read::Lost(count) => Text::from_format(format_args!("{count} lines were lost\r\n")),
            };
            let open = match &mut self.port {
                Some(open) => open,
                none => none.insert(Port::new(header, port, self.line, Wiring::plain(Ways::Speaks))?),
            };
            open.say(text.as_str().as_bytes());
        }
    }
}

/// From the call of a module until it is gone, with all that it had. The log waits until then.
///
/// Nobody answers the messages that a module can send in a session yet, so it hears that none opens. Who does answer them
/// begins with a [`Host`] that has sessions.
struct Served {
    port: Which,
    all: &'static Turns<Supply>,
    host: Host<NoSession>,
    /// What the port is for now. It is off while it has neither: a module may call, unless it only changes to something
    /// else.
    open: Option<Port<'static>>,
    line: Option<Listens>,
    /// It has to listen, also while `line` is not there yet.
    listens: bool,
    /// Something is on its way out. All of it is out before anything else is done.
    says: bool,
    speed: u32,
    feed: Option<Feed>,
    /// A card that hangs would turn off the 3.3 V, which the module may live from.
    supply: Option<Turn<'static, Supply>>,
    /// The ones that came and that the host did not take yet: it says when it has to do something first.
    waiting: Range<u8>,
    bytes: [u8; 64],
}

/// What a module had is not there any more when nobody talks to it.
impl Drop for Served {
    fn drop(&mut self) {
        gone(self.port, ModuleEnd::LetGo);
    }
}

impl Served {
    fn new(port: Which, all: &'static Turns<Supply>, line: Option<Listens>) -> Self {
        let place = match port {
            Which::Usart => ModulePort::Usart,
            Which::Lpuart => ModulePort::Lpuart,
        };
        let mut host = Host::without_sessions(Some(place));
        // It says to listen, which the port did until now.
        host.next(millis());
        host.called(millis());
        let (open, feed, supply) = (None, None, None);
        let (listens, says, speed, waiting, bytes) = (true, false, 0, 0..0, [0; 64]);
        Self { port, all, host, open, line, listens, says, speed, feed, supply, waiting, bytes }
    }

    /// Ready once it is gone.
    fn look(&mut self, loan: &Loan, context: &mut Context<'_>) -> Poll<Result<(), Closed>> {
        loop {
            if self.says
                && let Some(open) = &mut self.open
            {
                ready!(open.poll_out(context));
            }
            self.says = false;
            if self.listens {
                ready!(listen_on(&mut self.line, loan, self.port, context))?;
            }
            if let Some(order) = self.host.next(millis()) {
                self.obey(order, loan)?;
                continue;
            }
            let new = usize::from(self.waiting.start)..usize::from(self.waiting.end);
            if let Some(bytes) = self.bytes.get(new).filter(|bytes| !bytes.is_empty()) {
                self.waiting.start += self.host.feed(bytes, millis()) as u8;
                continue;
            }

            let wakes_at = self.host.wakes_at();
            if wakes_at.is_none() && self.open.is_none() {
                return Poll::Ready(Ok(()));
            }
            // It lives from them, so whatever it says after this is of a new start. It calls again when it has some.
            if let Some(why) = self.feed.as_ref().and_then(|feed| feed.look(Some(context.waker()))) {
                gone(self.port, ModuleEnd::NoPower(fault(why)));
                return Poll::Ready(Ok(()));
            }
            let came = match &mut self.open {
                Some(open) => open.poll_hear(context, &mut self.bytes).map(Some),
                None => pin!(CALLED.wait()).poll(context).map(|()| None),
            };
            match came {
                Poll::Ready(None) => self.host.called(millis()),
                Poll::Ready(Some(Came::Bytes(count))) => self.waiting = 0..count as u8,
                Poll::Ready(Some(Came::Quiet)) => {}
                Poll::Ready(Some(Came::Late(_) | Came::Wrong(_))) => self.host.line_error(millis()),
                // Bytes that came are not late, so the time is the last to look at.
                Poll::Pending => {
                    // One tick more, because a millisecond is no whole number of them and this may not be too early.
                    let wakes_at = wakes_at.map(|at| Instant::from_millis(at) + Duration::from_ticks(1));
                    ready!(until(wakes_at.or(Some(Instant::MAX)), context));
                    self.host.tick(millis());
                }
            }
        }
    }

    fn obey(&mut self, order: Order, loan: &Loan) -> Result<(), Closed> {
        match order {
            Order::Port(PortUse::Speak { speed, .. }) => {
                let line = Line::at(speed);
                match &mut self.open {
                    Some(open) => open.change(line).map_err(Closed::Unfit)?,
                    none => {
                        // What had the pins goes before others have them.
                        (self.line, self.listens) = (None, false);
                        *none = Some(Port::new(loan, self.port, line, Wiring::plain(Ways::Both))?);
                    }
                }
                self.speed = speed;
                PLUGGED.lock(|now| now.module.iter_mut().for_each(|(_, module)| module.speed = speed));
            }
            Order::Port(wanted) => {
                (self.open, self.line) = (None, None);
                self.listens = wanted != PortUse::Free;
            }
            Order::Send(packet) => {
                self.says = self.open.as_mut().is_some_and(|open| open.say(&packet).is_some());
            }
            Order::Power(power) => self.feed = (power == Power::On).then(Feed::new),
            Order::Connected => {
                defmt::info!("a module is there");
                // Another speed comes with the next order.
                let module = Connected { speed: self.speed, since: millis() };
                PLUGGED.lock(|now| now.module = Some((self.port, module)));
                loan.stay_behind(false);
                // The card may have them off right now, and the module does not wait for it.
                self.supply = self.all.try_take();
            }
            Order::OpenSession | Order::CloseSession => {}
            Order::Gone(why) => {
                gone(self.port, seen(why));
                loan.stay_behind(true);
                self.supply = None;
            }
        }
        Ok(())
    }
}

/// Since the start, in milliseconds.
fn millis() -> u64 {
    Instant::now().as_millis()
}

/// Ready at this time, or at once without one.
fn until(time: Option<Instant>, context: &Context<'_>) -> Poll<()> {
    match time {
        Some(time) if Instant::now() < time => {
            embassy_time_driver::schedule_wake(time.as_ticks(), context.waker());
            Poll::Pending
        }
        _ => Poll::Ready(()),
    }
}
