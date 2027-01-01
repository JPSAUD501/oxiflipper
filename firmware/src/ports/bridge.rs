// SPDX-License-Identifier: GPL-3.0-only

//! The adapter from a serial port of the header to USB. It has the pins and the cable together or neither of them. When
//! somebody takes one of the two, it gives the other back as well, and has both again once both are free.
//!
//! - Its pins do something only while a cable is in. Without one they rest, as those of an adapter without power.
//! - The 5 V of the header are not its own: the person turns them on. When a short circuit takes them away, it goes on.

use core::{
    cell::Cell,
    future::poll_fn,
    pin::pin,
    task::{Context, Poll},
};

use embassy_futures::select::{Either, select};
use embassy_time::Timer;
use oxiflipper_bridge::{Came, Own, START, Tally, Wire};
use oxiflipper_header::{Line, Parts, Pin};
use oxiflipper_ports::{Bridge, WakerSlot};
use oxiflipper_usb::{Raised, Serial, SerialState};

use super::{
    pins::wired,
    serial_ear::{TURNS, level},
};
use crate::{
    header::{
        Header, Loose,
        serial::{self, AWAY, Closed, Ways, Which, Whole, Wiring},
    },
    platform::cable::{Acts, CommandLine, Guest, Stage, Users},
    usb,
};

mod job;

pub use job::Wired;

/// What the device is on the cable while it is an adapter. There is one, for good.
pub struct Adapter<C> {
    pub between: Between,
    command_line: C,
}

/// What the role and the job have together.
pub struct Between {
    users: &'static Users,
    /// The Flipper's.
    name: Option<&'static str>,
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
        let between = Between {
            users,
            name,
            is_second: Cell::new(false),
            work: Cell::new(None),
            waits: WakerSlot::new(),
            tally: Tally::new(),
            own: Own::new(),
        };
        Self { between, command_line }
    }
}

impl Between {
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
                Ok(mut pins) => {
                    let adapter = oxiflipper_bridge::run(port, &mut pins, &how, &self.tally, &self.own);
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

impl<C: CommandLine> Acts for Adapter<C> {
    async fn act(&self, stage: Stage<'_>) {
        let between = &self.between;
        let is_second = between.is_second.get();
        let room = stage.room(SerialState::new(between.name, is_second));
        let job = async {
            let mut ports = Serial::both(&room);
            let [first, second] = &mut ports;
            let (own, other) = if is_second { (second, Some(first)) } else { (first, None) };
            let session = async |port: &mut Serial<'_>, guest: &Guest<'_>| {
                self.command_line.session(port, guest).await;
            };
            select(between.adapt(own), usb::beside(between.users, other, session)).await;
            // What came from the pins last still arrives, if somebody listens.
            usb::settle(&mut ports).await;
        };
        stage.play(&room, pin!(job)).await;
    }
}

/// All that it has of the header.
struct Pins {
    port: Whole,
    /// RTS and DTR.
    lines: Option<[Loose<'static>; 2]>,
    inverts: bool,
}

impl Pins {
    fn open(header: &Header<'static>, how: &Bridge) -> Result<Self, Closed> {
        let turns = how.sends_high.map(|sends_high| (TURNS, level(sends_high)));
        let wiring = Wiring { ways: Ways::Both, is_swapped: false, turns };
        let port = Whole::new(header, Which::from(how.uart), START, wiring)?;
        let lines = match lines(how) {
            Some([rts, dtr]) => Some([header.pin(rts)?, header.pin(dtr)?]),
            None => None,
        };
        Ok(Self { port, lines, inverts: how.inverts })
    }
}

impl Wire for Pins {
    fn poll_hear(&mut self, cx: &mut Context<'_>, room: &mut [u8]) -> Poll<Came> {
        let Some(hears) = self.port.hears() else { return Poll::Pending };
        hears.poll_hear(cx, room).map(|came| match came {
            serial::Came::Bytes(count) => Came::Bytes(count),
            serial::Came::Late(count) => Came::Lost(count),
            serial::Came::Wrong(_) => Came::Lost(1),
            serial::Came::Quiet => Came::Quiet,
        })
    }

    fn say(&mut self, bytes: &[u8]) -> usize {
        self.port.say(bytes).unwrap_or(0)
    }

    fn poll_said(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        self.port.poll_out(cx)
    }

    fn change(&mut self, line: Line) {
        if let Err(why) = self.port.change(line) {
            defmt::warn!("the adapter stays as it is: {}", defmt::Debug2Format(&why));
        }
    }

    /// As on any adapter, one that is raised is low.
    fn raise(&mut self, Raised { is_ready, asks_to_send }: Raised) {
        for (pin, is_raised) in self.lines.iter_mut().flatten().zip([asks_to_send, is_ready]) {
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
