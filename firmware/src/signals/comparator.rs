// SPDX-License-Identifier: GPL-3.0-only

//! The analog way in, which RFID and two kinds of iButton share.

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
use embassy_time::{Duration, Instant};
use oxiflipper_edges as edges;
use oxiflipper_ports::Heard;
use oxiflipper_signal::{Level, Pulse};

use super::{
    Dma,
    recorder::{Filter, Input, Recorder},
    wake_after,
};

/// What it takes to hear the antenna.
pub struct Ear<'b> {
    pub timer: Peri<'b, TIM2>,
    pub dma: Dma<'b>,
    pub comparator: Peri<'b, COMP1>,
    pub pin: Peri<'b, PC5>,
}

/// Makes the last input of the timer the output of the first comparator.
const COMPARATOR_1: u32 = 0b01 << 2;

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
        pac::COMP1.csr().write(|w| {
            w.set_pwrmode(PowerMode::MediumSpeed);
            // 0.6 V: upstream's name for it, `1_2VREFINT`, is one half of the reference of 1.2 V.
            w.set_inmsel(Inm::HalfVRef);
            w.set_brgen(true);
            w.set_scalen(true);
            w.set_hyst(Hysteresis::High);
            // The first input is that pin, which is analog while nobody makes anything else of it.
            w.set_inpsel(0);
            w.set_en(true);
        });
        let comparator = On(comparator);
        let input = Input { channel: 3, high: Level::High, filter: Filter::None, remap: COMPARATOR_1 };
        Listener {
            recorder: Recorder::new(timer, dma, Flex::new(pin), input, silence),
            ready: Some(Instant::now() + SETTLES),
            _comparator: comparator,
        }
    }
}

pub struct Listener<'b> {
    recorder: Recorder<'b>,
    /// When what it hears is worth something, until then.
    ready: Option<Instant>,
    _comparator: On<'b>,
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

struct On<'b>(#[expect(dead_code, reason = "it is off again before somebody else has it")] Peri<'b, COMP1>);

impl Drop for On<'_> {
    fn drop(&mut self) {
        pac::COMP1.csr().write_value(Default::default());
    }
}
