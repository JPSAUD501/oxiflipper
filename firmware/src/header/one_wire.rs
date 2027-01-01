// SPDX-License-Identifier: GPL-3.0-only

//! 1-Wire, as far as it is about the pin: when it is low, and what it is at which moment. What that means is for who asks:
//! a key, a thermometer, or something that pretends to be one.

use core::{cell::UnsafeCell, hint::black_box, task::Context};

use cortex_m::peripheral::DWT;
use embassy_futures::yield_now;
use embassy_stm32::{
    gpio::{Level, Pull},
    interrupt::typelevel::TIM1_UP_TIM16,
    pac::{
        self,
        exti::regs::Lines,
        gpio::{Gpio, regs::Bsrr},
    },
    peripherals::{PA2, TIM1},
};
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::Timer;
use oxiflipper_edges::Contact;
use oxiflipper_header::{Parts, Pin};
use oxiflipper_ibutton::Chip;

use super::{
    Claim, Header, Loose, Refusal,
    answer::{Alarm, Device},
    edges::Line,
    port,
};
use crate::{interrupts::Direct, turns::hold};

/// Beats of the core in a microsecond.
const MICROSECOND: u32 = 64;
/// The most for which nothing else may run, in microseconds. See docs/architecture/hardware.md.
const ALONE: u32 = 20;
/// A rest that is longer than this is left to the clock of the tasks, which is late by up to a tenth of a millisecond.
const LONG: u32 = 200;

/// We ask, on any pin.
pub struct Asks<'h> {
    pin: Loose<'h>,
}

impl<'h> Asks<'h> {
    pub fn new(header: &Header<'h>, pin: Pin) -> Result<Self, Refusal> {
        let mut pin = header.pin(pin)?;
        pin.drive_open(Level::High, Pull::Up);
        Ok(Self { pin })
    }

    /// Holds the wire low for `low` microseconds, looks at it `look` microseconds after it let go, and leaves it alone for
    /// `rest` more. Says whether the wire was high at the look. Between two of these everybody else has their turn, which
    /// 1-Wire does not mind.
    pub async fn slot(&mut self, low: u32, look: u32, rest: u32) -> bool {
        // In a short one, a device that hears a microsecond more takes a one for a zero.
        let is_high = if low + look <= ALONE {
            cortex_m::interrupt::free(|_| self.pull_and_look(low, look))
        } else {
            self.pull_and_look(low, look)
        };
        if rest > LONG {
            Timer::after_micros(rest.into()).await;
        } else {
            wait(DWT::cycle_count(), rest);
            yield_now().await;
        }
        is_high
    }

    fn pull_and_look(&mut self, low: u32, look: u32) -> bool {
        let start = DWT::cycle_count();
        self.pin.set(Level::Low);
        wait(start, low);
        self.pin.set(Level::High);
        wait(start, low + look);
        self.pin.level() == Level::High
    }

    /// Feeds a device over the wire while it works, such as one that writes. The wire is held high.
    pub fn feed(&mut self, is_on: bool) {
        if is_on {
            self.pin.drive(Level::High);
        } else {
            self.pin.drive_open(Level::High, Pull::Up);
        }
    }
}

fn wait(start: u32, microseconds: u32) {
    while DWT::cycle_count().wrapping_sub(start) < microseconds * MICROSECOND {}
}

/// The device is a chip on a pin, until this is dropped. Whoever asks there has the pull that holds the wire high.
///
/// It takes TIM1, so whoever has the header brings the bench to it.
pub struct Answerer<'h> {
    // Nobody asks any more, nothing rings, and then the wire is let go.
    _line: Line<'h>,
    _alarm: Alarm<'h>,
    _there: There,
    _pull: Option<NoPull>,
    _pin: Loose<'h>,
    _timer: Claim<'h>,
}

impl<'h> Answerer<'h> {
    /// TX, A6, B3 and C3 have no line of their own, so they are [`Unable`](Refusal::Unable).
    pub fn new(header: &Header<'h>, pin: Pin, chip: Chip) -> Result<Self, Refusal> {
        let contact = OnPin::new(pin).ok_or(Refusal::Unable)?;
        let claim = header.claim(Parts::TIMER_1)?;
        let mut wire = header.pin(pin)?;
        // A wire with nobody on it has to be quiet. Pin 17 has a pull of its own.
        wire.drive_open(Level::High, if pin == Pin::OneWire { Pull::None } else { Pull::Up });
        let pull = (pin == Pin::OneWire).then(NoPull::new);
        let there = There::put(Device::new(chip, contact));
        // SAFETY: the claim to it is there once.
        let timer = unsafe { TIM1::steal() };
        // SAFETY: whoever forgets what this gives leaves the chip there for good, and that is a `static`.
        let alarm = Alarm::new(timer, || unsafe {
            Direct::<TIM1_UP_TIM16>::new().run_alone(&(), |()| {
                if Alarm::has_rung() {
                    There::answer(Device::ring);
                }
            })
        });
        let line = Line::urgent(header, pin, || There::answer(Device::moved))?;
        Ok(Self { _line: line, _alarm: alarm, _there: there, _pull: pull, _pin: wire, _timer: claim })
    }

    /// Nobody asks the chip meanwhile, so this takes only a few microseconds.
    pub fn with<R>(&mut self, act: impl FnOnce(&mut Chip) -> R) -> Option<R> {
        There::with(|device| device.first_mut().map(|device| act(device.key())))
    }

    /// Wakes that one when a master told the chip something.
    pub fn wake_when_told(&self, cx: &Context<'_>) {
        TOLD.register(cx.waker());
    }
}

static TOLD: AtomicWaker = AtomicWaker::new();

/// The wire, which already drives. A reader at overdrive speed looks 2 us after it asks, so all is worked out before.
struct OnPin {
    line: Lines,
    port: Gpio,
    pin: u8,
}

impl OnPin {
    fn new(pin: Pin) -> Option<Self> {
        let (port, number) = port(pin);
        Some(Self { line: Lines(1 << pin.line()?), port, pin: number })
    }
}

impl Contact for OnPin {
    fn moved(&mut self) -> Option<bool> {
        let mut is_high = None;
        // As with the contact of the iButton.
        while pac::EXTI.pr(0).read().0 & self.line.0 != 0 {
            pac::EXTI.pr(0).write_value(self.line);
            is_high = Some(self.port.idr().read().0 & 1 << self.pin != 0);
        }
        is_high
    }

    fn now(&mut self) -> u32 {
        DWT::cycle_count()
    }

    fn pull(&mut self) {
        self.port.bsrr().write_value(Bsrr(1 << 16 << self.pin));
    }

    fn let_go(&mut self) {
        self.port.bsrr().write_value(Bsrr(1 << self.pin));
    }
}

/// What pulls at the antenna of RFID is off while this is there, because pin 17 is on the same antenna.
struct NoPull;

impl NoPull {
    fn new() -> Self {
        Self::hold(Level::Low);
        Self
    }

    fn hold(level: Level) {
        // SAFETY: it is a part of the bench, which whoever has pin 17 has too.
        hold(unsafe { PA2::steal() }, level);
    }
}

impl Drop for NoPull {
    fn drop(&mut self) {
        // As the bench has it.
        Self::hold(Level::High);
    }
}

/// The chip that the interrupts answer for.
struct There;

/// None or one. While there is none nothing of it is written, so the flash does not keep what it is then.
type Place = heapless::Vec<Device<Chip, OnPin>, 1>;

struct Shared(UnsafeCell<Place>);

// SAFETY: only `There` looks at it, and says there why nobody else does at the same time.
unsafe impl Sync for Shared {}

static DEVICE: Shared = Shared(UnsafeCell::new(Place::new()));

/// For whoever starts an app. An interrupt writes to these, so they are in the firmware even where all that answers is in
/// a [piece](crate::piece).
pub fn stays() {
    black_box((&DEVICE, &TOLD));
}

impl There {
    fn put(device: Device<Chip, OnPin>) -> Self {
        Self::with(|place| {
            place.clear();
            // There is room, as it is empty.
            _ = place.push(device);
        });
        Self
    }

    /// For a task.
    fn with<R>(act: impl FnOnce(&mut Place) -> R) -> R {
        cortex_m::interrupt::free(|_| {
            // SAFETY: no interrupt comes meanwhile, and none was in the middle of something when a task runs.
            act(unsafe { &mut *DEVICE.0.get() })
        })
    }

    /// For the interrupts of the wire and of the alarm.
    fn answer(act: impl FnOnce(&mut Device<Chip, OnPin>)) {
        // SAFETY: both are as urgent as each other, so only one is here at a time, and a task keeps both out.
        let device = unsafe { (*DEVICE.0.get()).first_mut() };
        if let Some(device) = device {
            act(device);
            if device.key().has_news() {
                TOLD.wake();
            }
        }
    }
}

impl Drop for There {
    fn drop(&mut self) {
        Self::with(Place::clear);
    }
}
