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

/// In microseconds. A card never stops, so this is when there is none.
const SILENCE: u32 = 50_000;

/// The reference takes up to 200 us to get there, and until then the comparator says anything.
const START: Duration = Duration::from_millis(1);

impl<'b> Ear<'b> {
    /// Hears whatever is on the antenna by then.
    pub async fn listen(self) -> Listener<'b> {
        let mut listener = self.open();
        poll_fn(|cx| listener.poll_ready(cx)).await;
        listener
    }

    /// The same for whoever cannot wait. The first thing it hears comes a little later.
    pub fn open(self) -> Listener<'b> {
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
            recorder: Recorder::new(timer, dma, Flex::new(pin), input, SILENCE),
            _comparator: comparator,
            starts_at: Some(Instant::now() + START),
        }
    }
}

pub struct Listener<'b> {
    recorder: Recorder<'b>,
    _comparator: On<'b>,
    /// None once the comparator is there.
    starts_at: Option<Instant>,
}

impl Listener<'_> {
    /// What comes next. Dropped halfway, it loses nothing.
    pub async fn hear(&mut self) -> edges::Heard {
        self.recorder.hear().await
    }

    /// What was heard since the last time, or it wakes the task when there may be more.
    pub fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        ready!(self.poll_ready(cx));
        self.recorder.poll_hear(cx, into)
    }

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let Some(starts_at) = self.starts_at else { return Poll::Ready(()) };
        let left = starts_at.saturating_duration_since(Instant::now());
        if left > Duration::MIN {
            wake_after(cx, left);
            return Poll::Pending;
        }
        self.recorder.forget();
        self.starts_at = None;
        Poll::Ready(())
    }
}

struct On<'b>(#[expect(dead_code, reason = "it is off again before somebody else has it")] Peri<'b, COMP1>);

impl Drop for On<'_> {
    fn drop(&mut self) {
        pac::COMP1.csr().write_value(Default::default());
    }
}
