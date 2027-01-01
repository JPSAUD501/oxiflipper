// SPDX-License-Identifier: GPL-3.0-only

//! The adapter from a serial port of the header to USB. It has the pins and the cable together or neither of them. When
//! somebody takes one of the two, it gives the other back as well, and has both again once both are free.
//!
//! - Its pins do something only while a cable is in. Without one they rest, as those of an adapter without power.
//! - The 5 V of the header are not its own: the person turns them on. When a short circuit takes them away, it goes on.

use core::{
    cell::Cell,
    future::{pending, poll_fn},
    pin::pin,
    task::{Context, Poll, ready},
};

use embassy_futures::select::{Either, select, select3};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_bridge::{Came, Hears, Lost, Own, START, Speaks, Tally, Wire};
use oxiflipper_header::{Line, Parts, Pin};
use oxiflipper_ports::{Bridge, BridgeNews, Computer, Holder, SerialBridge, Taken, WakerSlot};
use oxiflipper_usb::{By, Raised, Serial, SerialState, State, User};

use super::{
    pins::wired,
    serial_ear::{TURNS, level},
};
use crate::{
    arena::Arena,
    header::{
        Header, Loose,
        owner::{Ask, Loan, Wish},
        serial::{self, AWAY, Closed, Port, Which},
    },
    placed::Placed,
    platform::cable::{Claim, CommandLine, Guest, Role, Stage, Users},
    usb,
};

/// For whoever wants the pins or the cable meanwhile. It is what every tool calls it, in both languages.
const NAME: &str = "USB-UART";

/// How long the computer goes on seeing the adapter after its job, so that one with another setting finds the program at
/// the computer still there. Whoever wants the cable has it at once.
const STAYS: Duration = Duration::from_secs(1);

/// What the device is on the cable while it is an adapter. There is one, for good.
pub struct Adapter<C> {
    users: &'static Users,
    /// The Flipper's.
    name: Option<&'static str>,
    command_line: C,
    /// It is on the second of two ports.
    is_second: Cell<bool>,
    work: Cell<Option<Work>>,
    /// The role waits for work.
    waits: WakerSlot,
    tally: Tally,
    own: Own,
}

/// What a job gives to the role, for as long as it has the pins.
#[derive(Clone, Copy)]
struct Work {
    how: Bridge,
    header: Header<'static>,
}

impl<C> Adapter<C> {
    pub const fn new(users: &'static Users, name: Option<&'static str>, command_line: C) -> Self {
        Self {
            users,
            name,
            command_line,
            is_second: Cell::new(false),
            work: Cell::new(None),
            waits: WakerSlot::new(),
            tally: Tally::new(),
            own: Own::new(),
        }
    }

    fn give(&self, work: Option<Work>) {
        self.work.set(work);
        self.waits.wake();
    }

    async fn until<T>(&self, look: impl Fn(Option<Work>) -> Option<T>) -> T {
        poll_fn(|context| match look(self.work.get()) {
            Some(found) => Poll::Ready(found),
            None => {
                self.waits.register(context.waker());
                Poll::Pending
            }
        })
        .await
    }

    /// Between the pins and this port, one job after the other.
    async fn adapt(&self, port: &mut Serial<'_>) -> ! {
        loop {
            let Work { how, header } = self.until(|work| work).await;
            match Pins::open(&header, &how) {
                Ok(Pins { port: mut wire, mut lines }) => {
                    let raise = |raised| {
                        if let Some(lines) = &mut lines {
                            lines.raise(raised);
                        }
                    };
                    let adapter = oxiflipper_bridge::run(port, &mut wire, raise, &how, &self.tally, &self.own);
                    let over = self.until(|work| work.is_none().then_some(()));
                    match select(over, adapter).await {
                        Either::First(()) => {}
                        Either::Second(never) => never,
                    }
                }
                Err(why) => {
                    // The job hears that it lost them, and takes the work away.
                    defmt::warn!("the pins of the adapter do not open: {}", defmt::Debug2Format(&why));
                    Timer::after(AWAY).await;
                }
            }
        }
    }
}

impl<C: CommandLine> Role for Adapter<C> {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || async move {
            let is_second = self.is_second.get();
            let room = stage.room(SerialState::new(self.name, is_second));
            let job = async {
                let mut ports = Serial::both(&room);
                let [first, second] = &mut ports;
                let (own, other) = if is_second { (second, Some(first)) } else { (first, None) };
                let console = async {
                    let Some(port) = other else { pending().await };
                    let session = async |port: &mut Serial<'_>, guest: &Guest<'_>| {
                        self.command_line.session(port, guest).await;
                    };
                    usb::beside(self.users, port, session).await
                };
                select3(self.users.recalled(), self.adapt(own), console).await;
                // What came from the pins last still arrives, if somebody listens.
                usb::settle(&mut ports).await;
            };
            stage.play(&room, pin!(job)).await;
        })
    }
}

/// All that it has of the header.
struct Pins<'h> {
    port: Port<'h>,
    lines: Option<Lines<'h>>,
}

/// RTS and DTR.
struct Lines<'h> {
    pins: [Loose<'h>; 2],
    inverts: bool,
}

impl<'h> Pins<'h> {
    fn open(header: &Header<'h>, how: &Bridge) -> Result<Self, Closed> {
        let mut port = Port::new(header, Which::from(how.uart), START)?;
        if let Some(sends_high) = how.sends_high {
            port.speaks.take_turns(header.pin(TURNS)?, level(sends_high));
        }
        let lines = match lines(how) {
            Some([rts, dtr]) => Some(Lines { pins: [header.pin(rts)?, header.pin(dtr)?], inverts: how.inverts }),
            None => None,
        };
        Ok(Self { port, lines })
    }
}

impl Lines<'_> {
    /// As on any adapter, one that is raised is low.
    fn raise(&mut self, Raised { is_ready, asks_to_send }: Raised) {
        for (pin, is_raised) in self.pins.iter_mut().zip([asks_to_send, is_ready]) {
            pin.drive(level(is_raised == self.inverts));
        }
    }
}

/// The port, and pin 4 when it says who talks.
fn needs(how: &Bridge) -> Parts {
    let port = Which::from(how.uart).parts();
    if how.sends_high.is_some() { port.and(Parts::pin(TURNS)) } else { port }
}

/// RTS and DTR go nowhere when one of their pins is needed for more than that.
fn lines(how: &Bridge) -> Option<[Pin; 2]> {
    let [rts, dtr] = how.lines?.map(wired);
    let is_free = |pin| needs(how).both(Parts::pin(pin)) == Parts::NOTHING;
    (rts != dtr && is_free(rts) && is_free(dtr)).then_some([rts, dtr])
}

impl<'h> Wire for Port<'h> {
    type Hears = serial::Hears;
    type Speaks = serial::Speaks<'h>;

    fn halves(&mut self) -> (&mut Self::Hears, &mut Self::Speaks) {
        (&mut self.hears, &mut self.speaks)
    }

    fn change(&mut self, line: Line) {
        if let Err(why) = Port::change(self, line) {
            defmt::warn!("the adapter stays as it is: {}", defmt::Debug2Format(&why));
        }
    }
}

impl Hears for serial::Hears {
    async fn hear(&mut self, room: &mut [u8]) -> Came {
        match serial::Hears::hear(self, room).await {
            serial::Came::Bytes(count) => Came::Bytes(count),
            serial::Came::Late(count) => Came::Lost(count),
            serial::Came::Wrong(_) => Came::Lost(1),
            serial::Came::Quiet => Came::Quiet,
        }
    }
}

impl Speaks for serial::Speaks<'_> {
    async fn say(&mut self, bytes: &[u8]) {
        serial::Speaks::say(self, bytes).await;
    }
}

/// The port of a job that is the adapter.
pub struct Wired<C: 'static> {
    adapter: &'static Adapter<C>,
    how: Option<Bridge>,
    has: Has,
    /// It stays for a moment after a job.
    claim: Option<Claim<'static>>,
    told: Option<Computer>,
}

enum Has {
    Nothing,
    /// Somebody else has the pins or the cable. Asks again then.
    Away(Instant),
    Comes(Wish),
    Pins(Loan),
}

impl<C> Wired<C> {
    pub const fn new(adapter: &'static Adapter<C>) -> Self {
        Self { adapter, how: None, has: Has::Nothing, claim: None, told: None }
    }

    /// Since the job began, for each direction.
    pub fn lost(&self) -> Lost {
        self.adapter.tally.lost()
    }
}

impl<C: CommandLine> Wired<C> {
    /// Asks for both, or changes nothing for whoever has one of them.
    fn take(&mut self, how: &Bridge, takes_over: bool) -> Result<(), Taken> {
        let Adapter { users, is_second, .. } = self.adapter;
        if !takes_over && let Some(user) = users.look().user {
            return Err(on_the_cable(user));
        }
        let pins = lines(how).into_iter().flatten().fold(needs(how), |parts, pin| parts.and(Parts::pin(pin)));
        // The drivers keep the chip awake while they are on, so without a cable it may sleep.
        let wish = Ask::new(NAME, pins).taking_over(takes_over).asleep().lend()?;
        let is_the_same = is_second.replace(how.is_second) == how.is_second;
        if !(is_the_same && self.claim.as_ref().is_some_and(Claim::goes_on)) {
            let by = if takes_over { By::Person } else { By::Program };
            self.claim = Some(users.claim(NAME, by, self.adapter).map_err(on_the_cable)?);
        }
        self.has = Has::Comes(wish);
        Ok(())
    }

    /// Gives both back, and asks for them again in a while.
    fn lose(&mut self) {
        self.adapter.give(None);
        self.claim = None;
        self.has = Has::Away(Instant::now() + AWAY);
    }

    /// Ready with how it is once both are there or on their way. Until then the waker hears when to look again.
    fn poll_both(&mut self, cx: &mut Context<'_>) -> Poll<Computer> {
        loop {
            match &mut self.has {
                Has::Nothing => return Poll::Pending,
                Has::Away(until) => {
                    let Some(how) = self.how.filter(|_| Instant::now() >= *until) else {
                        embassy_time_driver::schedule_wake(until.as_ticks(), cx.waker());
                        return Poll::Pending;
                    };
                    if self.take(&how, false).is_err() {
                        self.has = Has::Away(Instant::now() + AWAY);
                    }
                }
                Has::Comes(wish) => match (wish.look(Some(cx.waker())), self.how) {
                    (Poll::Ready(Ok(loan)), Some(how)) => {
                        self.adapter.give(Some(Work { how, header: *loan }));
                        self.has = Has::Pins(loan);
                    }
                    (Poll::Ready(_), _) => self.lose(),
                    (Poll::Pending, _) => break,
                },
                Has::Pins(loan) => {
                    if loan.look(Some(cx.waker())).is_pending() {
                        break;
                    }
                    self.lose();
                }
            }
        }
        let state = self.claim.as_ref().map_or(State::Lost, Claim::state);
        match state {
            State::NoCable => Poll::Ready(Computer::Unplugged),
            State::Here => Poll::Ready(self.adapter.tally.computer()),
            State::Waits | State::NoRoom => Poll::Ready(Computer::Closed),
            State::Over | State::Lost => {
                self.lose();
                self.poll_both(cx)
            }
        }
    }
}

fn on_the_cable(user: User) -> Taken {
    let (User::Program(who) | User::Job(who)) = user;
    Taken { by: Holder::of(who.as_str()), is_cable: true }
}

impl<C: CommandLine> SerialBridge for Wired<C> {
    fn begin(&mut self, how: &Bridge, takes_over: bool) -> Result<(), Taken> {
        self.rest();
        self.take(how, takes_over)?;
        (self.how, self.told) = (Some(*how), None);
        self.adapter.tally.starts_over();
        Ok(())
    }

    fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<BridgeNews> {
        if self.how.is_none() {
            return Poll::Pending;
        }
        // While somebody else has one of the two, this is as an adapter that nobody plugged in.
        let now = match self.poll_both(cx) {
            Poll::Ready(computer) => computer,
            Poll::Pending => Computer::Unplugged,
        };
        if self.told != Some(now) {
            self.told = Some(now);
            return Poll::Ready(BridgeNews::Computer(now));
        }
        if let Some(claim) = &self.claim {
            // Only for its waker: what it says now was told above.
            _ = claim.poll_state(cx, Some(claim.state()));
        }
        let passed = self.adapter.tally.passed(cx.waker());
        Poll::Ready(BridgeNews::Passed(ready!(passed.map_or(Poll::Pending, Poll::Ready))))
    }

    fn poll_send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        self.adapter.own.poll_say(cx, bytes)
    }

    fn rest(&mut self) {
        if self.how.take().is_none() {
            return;
        }
        // The pins are free as soon as the role let go of them, and that is the next thing it does.
        self.adapter.give(None);
        self.has = Has::Nothing;
        if let Some(claim) = &self.claim {
            claim.stays(STAYS);
        }
    }
}

impl<C> Drop for Wired<C> {
    fn drop(&mut self) {
        self.adapter.give(None);
    }
}
