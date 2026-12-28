// SPDX-License-Identifier: GPL-3.0-only

//! The two antennas for cards, each with a field that says nothing. The field is on inside of [`Switch::rfid`] or
//! [`Switch::nfc`], and goes with it.

use core::{
    cell::Cell,
    convert::Infallible,
    task::{Context, Poll},
};

use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri,
    peripherals::{PA2, PB13, PB14, TIM1},
};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, Timer};
use oxiflipper_design::Text;
use oxiflipper_edges::Beat;
use oxiflipper_ports::{
    Permit, WakerSlot,
    bench::{Coil, Field, Refused, Wrong},
};
use oxiflipper_st25r3916::{Fault, IDENTITY};

use crate::{bench::Silent, power, radios::nfc::Nfc, signals::rfid};

/// How often the NFC chip is asked whether its field is still there.
const LOOK: Duration = Duration::from_millis(250);

/// Between the test, which wants a field, and what has it on.
pub struct Switch {
    /// None is for no field.
    wanted: Signal<NoopRawMutex, Option<Wanted>>,
    lost: Cell<Option<Refused>>,
    waker: WakerSlot,
}

#[derive(Clone, Copy)]
enum Wanted {
    Rfid(Beat),
    Nfc,
}

/// What the bench has for the field of RFID.
pub struct Rfid<'b> {
    pub timer: Peri<'b, TIM1>,
    pub out: &'b mut Silent<PB13>,
    pub pull: Peri<'b, PA2>,
    pub contact: Peri<'b, PB14>,
}

impl Switch {
    pub const fn new() -> Self {
        Self { wanted: Signal::new(), lost: Cell::new(None), waker: WakerSlot::new() }
    }

    fn lose(&self, why: Refused) {
        self.lost.set(Some(why));
        self.waker.wake();
    }

    /// Nothing in the device measures this field, so it is lost to nobody but another one.
    pub async fn rfid(&self, Rfid { mut timer, out, mut pull, mut contact }: Rfid<'_>) -> Infallible {
        let mut wanted = None;
        loop {
            let _no_charging = wanted.is_some().then(power::pause_charging);
            let field = match wanted {
                Some(Wanted::Rfid(beat)) => {
                    let (pull, contact) = (pull.reborrow(), contact.reborrow());
                    rfid::Field::of(timer.reborrow(), out, pull, contact, beat)
                }
                Some(Wanted::Nfc) | None => None,
            };
            if wanted.is_some() && field.is_none() {
                self.lose(Refused::Unsupported);
            }
            wanted = self.wanted.wait().await;
        }
    }

    pub async fn nfc(&self, mut chip: Nfc<'_>) -> Infallible {
        let mut wanted = None;
        loop {
            let shine = async {
                match wanted {
                    None => core::future::pending().await,
                    Some(Wanted::Nfc) => shine(&mut chip).await,
                    Some(Wanted::Rfid(_)) => Refused::Unsupported,
                }
            };
            wanted = match select(self.wanted.wait(), shine).await {
                Either::First(next) => next,
                Either::Second(why) => {
                    self.lose(why);
                    None
                }
            };
        }
    }
}

/// Until the field is gone although nobody wanted that.
async fn shine(chip: &mut Nfc<'_>) -> Refused {
    let _no_charging = power::pause_charging();
    match keep_on(chip).await {
        Ok(()) | Err(Fault::Oscillator | Fault::Stuck) => Refused::Stuck,
        Err(Fault::Bus) => Refused::Failed,
        Err(Fault::WrongChip(identity)) => Refused::Wrong(Wrong {
            what: Text::of("ST25R3916 IC_IDENTITY"),
            measured: identity.into(),
            expected: IDENTITY.into(),
        }),
    }
}

async fn keep_on(chip: &mut Nfc<'_>) -> Result<(), Fault> {
    let mut field = chip.shine().await?;
    while field.is_on()? {
        Timer::after(LOOK).await;
    }
    Ok(())
}

impl Coil for &Switch {
    fn field(&mut self, field: Field, _: &dyn Permit) -> Result<(), Refused> {
        let wanted = match field {
            Field::Nfc => Wanted::Nfc,
            Field::Rfid { period, pulse } => Wanted::Rfid(beat(period, pulse).ok_or(Refused::Unsupported)?),
        };
        self.lost.set(None);
        self.wanted.signal(Some(wanted));
        Ok(())
    }

    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<Refused> {
        self.waker.register(cx.waker());
        self.lost.take().map_or(Poll::Pending, Poll::Ready)
    }

    fn rest(&mut self) {
        self.wanted.signal(None);
    }
}

/// The two values as upstream writes them to its timer: a wave has one tick more than the first, and the coil has current
/// for as many as the second. None is for a current that never ends, or never flows.
fn beat(period: u16, pulse: u16) -> Option<Beat> {
    let period = period.checked_add(1)?;
    let off = period.checked_sub(pulse)?;
    (off > 0 && pulse > 0).then_some(Beat { period, off })
}
