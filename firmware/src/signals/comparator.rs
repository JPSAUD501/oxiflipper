// SPDX-License-Identifier: GPL-3.0-only

//! The analog way in, which RFID and two kinds of iButton share. The signal of a CC1101 on the header comes in through it
//! too, because no timer has an input on that pin.

use core::{
    future::poll_fn,
    task::{Context, Poll, ready},
};

use embassy_stm32::{
    Peri,
    gpio::Flex,
    pac::{
        self,
        comp::vals::{Hysteresis, Inm, PowerMode},
    },
    peripherals::{COMP1, PC5, TIM2},
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_edges as edges;
use oxiflipper_ports::Heard;
use oxiflipper_signal::{Level, Pulse};

use super::{
    Dma,
    recorder::{Filter, Input, Recorder},
    wake_after,
};
use crate::held::{Held, keep_still};

/// What it takes to hear the antenna.
pub struct Ear<'b> {
    pub timer: Peri<'b, TIM2>,
    pub dma: Dma<'b>,
    pub comparator: Peri<'b, COMP1>,
    pub pin: Peri<'b, PC5>,
}

/// Makes the last input of the timer the output of the first comparator.
pub(super) const COMPARATOR_1: u32 = 0b01 << 2;

/// The reference of the comparator takes up to 200 us to get there.
const SETTLES: Duration = Duration::from_millis(1);

impl<'b> Ear<'b> {
    /// # Safety
    ///
    /// Only one of the two is used at a time.
    pub(crate) unsafe fn clone_unchecked(&self) -> Self {
        // SAFETY: the caller sees to it.
        unsafe {
            Self {
                timer: self.timer.clone_unchecked(),
                dma: self.dma.clone_unchecked(),
                comparator: self.comparator.clone_unchecked(),
                pin: self.pin.clone_unchecked(),
            }
        }
    }

    /// Hears whatever is on the antenna once the comparator is ready. `silence` is how many microseconds without an edge
    /// are one.
    pub fn listen(self, silence: u32) -> Listener<'b> {
        let Self { timer, dma, comparator, pin } = self;
        let comparator = Comparator::new(comparator, Place::Antenna);
        let input = Input { channel: 3, high: Level::High, filter: Filter::None, remap: COMPARATOR_1 };
        Listener {
            recorder: Recorder::new(timer, dma, Flex::new(pin), input, silence),
            ready: Some(Instant::now() + SETTLES),
            _comparator: comparator,
            _still: keep_still(),
        }
    }
}

pub struct Listener<'b> {
    recorder: Recorder<'b>,
    /// When what it hears is worth something, until then.
    ready: Option<Instant>,
    _comparator: Comparator<'b>,
    _still: Held,
}

impl Listener<'_> {
    /// What comes next. Dropped halfway, it loses nothing.
    pub async fn hear(&mut self) -> edges::Heard {
        poll_fn(|cx| self.poll_ready(cx)).await;
        self.recorder.hear().await
    }

    /// What was heard since the last time, or it wakes the task when there may be more.
    pub fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        ready!(self.poll_ready(cx));
        self.recorder.poll_hear(cx, into)
    }

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        if let Some(ready) = self.ready {
            let left = ready.saturating_duration_since(Instant::now());
            if left > Duration::MIN {
                wake_after(cx, left);
                return Poll::Pending;
            }
            self.recorder.lose();
            self.ready = None;
        }
        Poll::Ready(())
    }
}

/// What the first comparator looks at. The pin is analog while nobody makes anything else of it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// C5, against 0.6 V: upstream's name for that, `1_2VREFINT`, is one half of the reference of 1.2 V.
    Antenna = 0,
    /// B2, against the whole reference. A wire that has 3.3 V or nothing is far from it either way.
    Header = 1,
}

/// The comparator, while it looks.
pub struct Comparator<'b>(#[expect(dead_code, reason = "it is off again before somebody else has it")] Peri<'b, COMP1>);

impl<'b> Comparator<'b> {
    /// It looks at B2, the data of a CC1101 there.
    pub async fn on_header(comparator: Peri<'b, COMP1>) -> Self {
        let looks = Self::new(comparator, Place::Header);
        Timer::after(SETTLES).await;
        looks
    }

    fn new(comparator: Peri<'b, COMP1>, place: Place) -> Self {
        pac::COMP1.csr().write(|w| {
            w.set_pwrmode(PowerMode::MediumSpeed);
            w.set_inmsel(match place {
                Place::Antenna => Inm::HalfVRef,
                Place::Header => Inm::VRef,
            });
            w.set_brgen(place == Place::Antenna);
            w.set_scalen(true);
            w.set_hyst(Hysteresis::High);
            w.set_inpsel(place as u8);
            w.set_en(true);
        });
        Self(comparator)
    }
}

impl Drop for Comparator<'_> {
    fn drop(&mut self) {
        pac::COMP1.csr().write_value(Default::default());
    }
}
