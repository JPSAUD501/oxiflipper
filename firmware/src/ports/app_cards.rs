// SPDX-License-Identifier: GPL-3.0-only

//! Cards of 125 kHz, contact keys and 1-Wire for an app: what [`oxiflipper_app_cards`] needs of the device. What the app
//! may do, and what comes in which order, is there.

use core::{
    future::Future,
    sync::atomic::AtomicU32,
    task::{Context, Poll},
};

use embassy_time::{Duration, Timer, with_timeout};
use oxiflipper_app_cards::{Heard, Host, Master, Served};
use oxiflipper_edges::Slot;
use oxiflipper_header::Pin as Wire;
use oxiflipper_ibutton::Chip;
use oxiflipper_kit::{By, Pin, Refusal};
use oxiflipper_ports::{Card, Clock, Coil, Holder};

use super::{
    clock::Ticking,
    coil::{self, RfidCoil},
    contact::IButton,
};
use crate::{
    bench::Bench,
    header::{
        self,
        edges::is_high,
        modules,
        one_wire::{Answerer, Asks},
        owner::{self, Ask, HeldBench, Loan, Parts},
    },
    shared::Shared,
    signals::{Dma, Ear, Lane, Rings, ibutton},
    turns::Turn,
};

/// How long to wait for whoever lets go of a pin. It does so at once, so one that does not is stuck.
const PATIENCE: Duration = Duration::from_millis(500);

/// What the antenna needs: see [`RfidCoil::new`].
pub type Memory = [[AtomicU32; 1024]; 2];

/// The device, for one app at a time.
pub struct Device {
    name: Holder,
    shared: &'static Shared,
    card: &'static dyn Card,
    rings: &'static Memory,
}

impl Device {
    /// `name` is what a person reads who wants a pin that the app has. The card is a desk that nobody else has.
    pub fn new(name: &str, shared: &'static Shared, card: &'static dyn Card, rings: &'static mut Memory) -> Self {
        Self { name: Holder::of(name), shared, card, rings }
    }

    async fn lend(&self, parts: Parts) -> Result<Loan, Refusal> {
        let wish = Ask::new(self.name.as_str(), parts).lend().map_err(|taken| Refusal::InUse(who(&taken.by)))?;
        match with_timeout(PATIENCE, wish).await {
            Ok(Ok(loan)) => Ok(loan),
            _ => Err(Refusal::InUse(By::Other)),
        }
    }
}

/// The bench, with the memory for its DMA.
pub struct OnBench {
    turn: Turn<'static, Bench>,
    rings: Rings<'static>,
}

impl OnBench {
    fn ear(&mut self) -> (Ear<'_>, ibutton::Wire<'_>) {
        let Self { turn, rings } = self;
        let bench = &mut **turn;
        let dma = Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        };
        let ear = Ear {
            timer: bench.timer_2.reborrow(),
            dma,
            comparator: bench.rfid_comparator.reborrow(),
            pin: bench.rfid_in.reborrow(),
        };
        let wire = ibutton::Wire {
            contact: bench.ibutton.reborrow(),
            line: bench.line_14.reborrow(),
            edge: &mut bench.line_14_interrupt,
            timer: bench.timer_1.reborrow(),
            alarm: &mut bench.timer_1_round,
            pull: bench.nfc_or_rfid.reborrow(),
        };
        (ear, wire)
    }
}

impl Host for Device {
    type Bench = OnBench;
    type Contact<'b> = IButton<'b>;
    type Master = Asking;
    type Chip = Answering;

    fn clock(&self) -> &dyn Clock {
        &Ticking
    }

    fn card(&self) -> &dyn Card {
        self.card
    }

    fn try_bench(&self) -> Option<OnBench> {
        // There is one turn at a time, so nobody else has the memory.
        self.shared.bench.try_take().map(|turn| OnBench { turn, rings: Rings::again(self.rings) })
    }

    fn wanted(&self) -> impl Future<Output = ()> {
        self.shared.bench.wanted()
    }

    async fn with_coil(&self, bench: &mut OnBench, work: impl AsyncFnOnce(&mut dyn Coil)) {
        let OnBench { turn, rings } = bench;
        let bench = &mut **turn;
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        });
        let parts = coil::Parts {
            timer_1: bench.timer_1.reborrow(),
            timer_2: bench.timer_2.reborrow(),
            out: &mut bench.rfid_out,
            pull: bench.nfc_or_rfid.reborrow(),
            contact: bench.ibutton.reborrow(),
            clock: bench.rfid_carrier.reborrow(),
            comparator: bench.rfid_comparator.reborrow(),
            input: bench.rfid_in.reborrow(),
        };
        work(&mut RfidCoil::new(parts, &lane)).await;
    }

    fn contact<'b>(&'b self, bench: &'b mut OnBench) -> IButton<'b> {
        let (ear, wire) = bench.ear();
        IButton::new(wire, ear)
    }

    fn is_on_bench(&self, pin: Pin) -> bool {
        Parts::pin(wired(pin)).meets(Parts::BROUGHT)
    }

    async fn open(&self, pin: Pin, bench: Option<OnBench>) -> Result<Asking, Refusal> {
        let pin = wired(pin);
        let loan = self.lend(Parts::pin(pin)).await?;
        // SAFETY: what is made with it is in the same struct, and dropped before it.
        let bench = bench.map(|OnBench { turn, .. }| unsafe { HeldBench::new(turn) });
        let header = bench.as_ref().map_or(*loan, |bench| loan.with(bench.brings()));
        let asks = Asks::new(&header, pin).map_err(refused)?;
        Ok(Asking { asks, pin, loan, _bench: bench })
    }

    async fn be(&self, pin: Pin, bench: OnBench, chip: &Chip) -> Result<Answering, Refusal> {
        let pin = wired(pin);
        // It hears the wire by a line, which another pin may use. That of pin 17 comes with the bench.
        let line = pin.line().map_or(Parts::NOTHING, Parts::line).without(Parts::BROUGHT);
        let loan = self.lend(Parts::pin(pin).and(line)).await?;
        // SAFETY: as above.
        let bench = unsafe { HeldBench::new(bench.turn) };
        let answerer = Answerer::new(&loan.with(bench.brings()), pin, chip.clone()).map_err(refused)?;
        Ok(Answering { answerer, pin, loan, _bench: bench })
    }
}

/// Asks the chips on a pin.
pub struct Asking {
    asks: Asks<'static>,
    pin: Wire,
    loan: Loan,
    _bench: Option<HeldBench>,
}

impl Master for Asking {
    async fn slot(&mut self, Slot { low, look, rest }: Slot) -> bool {
        if low > 0 {
            return self.asks.slot(low, look.unwrap_or_default(), rest).await || look.is_none();
        }
        let is_high = is_high(self.pin);
        if rest > 0 {
            Timer::after_micros(rest.into()).await;
        }
        is_high || look.is_none()
    }

    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<By> {
        poll_lost(&self.loan, self.pin, cx)
    }
}

/// Is a chip on a pin.
pub struct Answering {
    answerer: Answerer<'static>,
    pin: Wire,
    loan: Loan,
    _bench: HeldBench,
}

impl Served for Answering {
    fn say(&mut self, code: u8, says: &[u8]) -> bool {
        self.answerer.with(|chip| chip.say(code, says)).unwrap_or_default()
    }

    fn poll_told(&mut self, cx: &mut Context<'_>) -> Poll<Heard> {
        self.answerer.wake_when_told(cx);
        let heard = self.answerer.with(|chip| match chip.told() {
            Some(told) => Some(Heard::Told(told)),
            None => chip.has_lost().then_some(Heard::Lost),
        });
        heard.flatten().map_or(Poll::Pending, Poll::Ready)
    }

    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<By> {
        poll_lost(&self.loan, self.pin, cx)
    }
}

fn poll_lost(loan: &Loan, pin: Wire, cx: &Context<'_>) -> Poll<By> {
    loan.look(Some(cx.waker())).map(|_| owner::user(Parts::pin(pin)).map_or(By::Other, |by| who(&by)))
}

/// A module has no name in the table of the pins.
fn who(by: &Holder) -> By {
    if by.as_str().is_empty() && modules::connected().is_some() { By::Module } else { By::Other }
}

/// As the header says it.
const fn refused(why: header::Refusal) -> Refusal {
    match why {
        header::Refusal::InUse => Refusal::InUse(By::Other),
        header::Refusal::Unable => Refusal::NotPossible,
        header::Refusal::Broken => Refusal::Damaged,
    }
}

/// Both lists have the pins in the order of the header.
const fn wired(pin: Pin) -> Wire {
    Wire::ALL[pin as usize]
}
