// SPDX-License-Identifier: GPL-3.0-only

//! The Bluetooth radio as a test uses it. ST's program on the second core does the tests, and only the full one can.

use core::{
    cell::Cell,
    convert::Infallible,
    mem,
    task::{Context, Poll},
};

use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use oxiflipper_bluetooth::Power;
use oxiflipper_ports::{
    Permit, WakerSlot,
    bench::{self, Air, Holder, Refused, Sample, Wave},
};
use oxiflipper_second_core::{self as second_core, Channel, Kind, Speed, Taken, Test, Use};

use super::NAME;
use crate::{
    bluetooth::{Bluetooth, Fault, Order, State},
    platform::roles::{Hold, Roles, Standing},
};

/// The radio with nobody connected, for as long as this is there. Who was connected comes back by themselves after it.
pub async fn take(roles: &Roles) -> Result<Hold<'_>, Refused> {
    let found = roles.bluetooth().found().and_then(|found| found.stack);
    if found.is_none_or(|stack| stack.kind != Kind::Full) {
        return Err(Refused::Unsupported);
    }
    let hold = roles.take(NAME, Use::Tests, false).map_err(|taken| match taken {
        Taken::By(who) => Refused::Busy(who),
        Taken::Closed => Refused::Busy(Holder::default()),
    })?;
    let mut standing = hold.standing();
    while !is_ready(standing)? {
        standing = hold.changed(standing).await;
    }
    Ok(hold)
}

/// Whether the tests can begin.
fn is_ready(standing: Standing) -> Result<bool, Refused> {
    match standing {
        Standing::Has(State::Alone(_)) => Ok(true),
        Standing::Has(State::Broken(Fault::NoStack | Fault::Unfit(_))) => Err(Refused::Unsupported),
        Standing::Has(State::Broken(_)) => Err(Refused::Failed),
        Standing::Lost => Err(Refused::Busy(Holder::default())),
        Standing::Has(_) | Standing::Waits => Ok(false),
    }
}

/// Between the test and the second core.
pub struct Radio {
    /// None is for no test.
    wanted: Signal<NoopRawMutex, Option<Test>>,
    lost: Cell<Option<Refused>>,
    dbm: Cell<i8>,
    /// None until the second core said it.
    count: Cell<Option<u32>>,
    waker: WakerSlot,
}

impl Radio {
    pub const fn new() -> Self {
        Self {
            wanted: Signal::new(),
            lost: Cell::new(None),
            dbm: Cell::new(0),
            count: Cell::new(None),
            waker: WakerSlot::new(),
        }
    }

    fn lose(&self, why: Refused) {
        self.lost.set(Some(why));
        self.waker.wake();
    }

    /// Goes on beside the job, for as long as it has the radio.
    pub async fn tend(&self, hold: &Hold<'_>, bluetooth: &Bluetooth) -> Infallible {
        let lost = async {
            let mut standing = hold.standing();
            loop {
                if let Err(why) = is_ready(standing) {
                    self.lose(why);
                }
                standing = hold.changed(standing).await;
            }
        };
        let work = async {
            {
                let mut said = bluetooth.news();
                (said.count, said.is_test_refused) = (None, false);
            }
            loop {
                let heard = bluetooth.hear(|said| {
                    let heard = (said.count.take(), said.strength.take(), mem::take(&mut said.is_test_refused));
                    Some(heard).filter(|heard| *heard != (None, None, false))
                });
                match select(self.wanted.wait(), heard).await {
                    Either::First(test) => {
                        self.count.set(None);
                        bluetooth.order(Order::Test(test));
                    }
                    Either::Second((count, strength, is_refused)) => {
                        if count.is_some() {
                            self.count.set(count);
                            self.waker.wake();
                        }
                        if let Some(dbm) = strength {
                            self.dbm.set(dbm.clamp(i8::MIN.into(), i8::MAX.into()) as i8);
                        }
                        if is_refused {
                            self.lose(Refused::Failed);
                        }
                    }
                }
            }
        };
        match select(lost, work).await {
            Either::First(never) | Either::Second(never) => never,
        }
    }

    fn begin(&self, wave: &Wave, test: impl FnOnce(Channel, bench::Bluetooth) -> Test) -> Result<u32, Refused> {
        let Wave::Bluetooth { channel: number, says } = *wave else { return Err(Refused::Unsupported) };
        let channel = Channel::new(number).ok_or(Refused::Unsupported)?;
        self.lost.set(None);
        self.dbm.set(0);
        self.wanted.signal(Some(test(channel, says)));
        Ok(2_402_000 + 2_000 * u32::from(number))
    }
}

const fn speed(is_fast: bool) -> Speed {
    if is_fast { Speed::TwoMegabits } else { Speed::OneMegabit }
}

const fn pattern(pattern: bench::Pattern) -> second_core::Pattern {
    match pattern {
        bench::Pattern::Prbs9 => second_core::Pattern::Random,
        bench::Pattern::Halves => second_core::Pattern::FourAndFour,
        bench::Pattern::Alternating => second_core::Pattern::OneAndOne,
        bench::Pattern::Prbs15 => second_core::Pattern::RandomLong,
        bench::Pattern::Ones => second_core::Pattern::Ones,
        bench::Pattern::Zeros => second_core::Pattern::Zeros,
    }
}

impl Air for &Radio {
    fn listen(&mut self, wave: &Wave) -> Result<u32, Refused> {
        self.begin(wave, |channel, says| match says {
            bench::Bluetooth::Carrier { .. } => Test::Strength { channel },
            bench::Bluetooth::Packets { is_fast, .. } => Test::Listen { channel, speed: speed(is_fast) },
        })
    }

    /// The second core sends its packets with the power that it always has, and only a carrier with another one.
    fn send(&mut self, wave: &Wave, _: &dyn Permit) -> Result<u32, Refused> {
        self.begin(wave, |channel, says| match says {
            bench::Bluetooth::Carrier { power } => {
                Test::Carrier { channel, power: Power::up_to_dbm(power.try_into().unwrap_or(i8::MAX)) }
            }
            bench::Bluetooth::Packets { is_fast, pattern: has, .. } => {
                Test::Send { channel, pattern: pattern(has), speed: speed(is_fast) }
            }
        })
    }

    fn poll_end(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Refused>> {
        self.waker.register(cx.waker());
        self.lost.take().map_or(Poll::Pending, |why| Poll::Ready(Err(why)))
    }

    fn sample(&mut self) -> Sample {
        Sample { dbm: self.dbm.get(), packets: self.count.get() }
    }

    fn poll_count(&mut self, cx: &mut Context<'_>) -> Poll<u32> {
        self.waker.register(cx.waker());
        if let Some(count) = self.count.get() {
            return Poll::Ready(count);
        }
        if !self.wanted.signaled() {
            self.wanted.signal(None);
        }
        Poll::Pending
    }

    fn rest(&mut self) {
        self.wanted.signal(None);
    }
}
