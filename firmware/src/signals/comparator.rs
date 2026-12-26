// SPDX-License-Identifier: GPL-3.0-only

//! The analog way in, which RFID and two kinds of iButton share. The signal of a CC1101 on the header comes in through it
//! too, because no timer has an input on that pin.

use embassy_stm32::{
    Peri,
    gpio::Flex,
    pac::{
        self,
        comp::vals::{Hysteresis, Inm, PowerMode},
    },
    peripherals::{COMP1, PC5, TIM2},
};
use embassy_time::Timer;
use oxiflipper_edges::Heard;
use oxiflipper_signal::Level;

use super::{
    Dma,
    recorder::{Filter, Input, Recorder},
};

/// What it takes to hear the antenna.
pub struct Ear<'b> {
    pub timer: Peri<'b, TIM2>,
    pub dma: Dma<'b>,
    pub comparator: Peri<'b, COMP1>,
    pub pin: Peri<'b, PC5>,
}

/// Makes the last input of the timer the output of the first comparator.
pub(super) const COMPARATOR_1: u32 = 0b01 << 2;

/// In microseconds. A card never stops, so this is when there is none.
const SILENCE: u32 = 50_000;

impl<'b> Ear<'b> {
    /// Hears whatever is on the antenna by then.
    pub async fn listen(self) -> Listener<'b> {
        let Self { timer, dma, comparator, pin } = self;
        let comparator = Comparator::new(comparator, Place::Antenna).await;
        let input = Input { channel: 3, high: Level::High, filter: Filter::None, remap: COMPARATOR_1 };
        Listener { recorder: Recorder::new(timer, dma, Flex::new(pin), input, SILENCE), _comparator: comparator }
    }
}

pub struct Listener<'b> {
    recorder: Recorder<'b>,
    _comparator: Comparator<'b>,
}

impl Listener<'_> {
    /// What comes next. Dropped halfway, it loses nothing.
    pub async fn hear(&mut self) -> Heard {
        self.recorder.hear().await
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
        Self::new(comparator, Place::Header).await
    }

    async fn new(comparator: Peri<'b, COMP1>, place: Place) -> Self {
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
        let on = Self(comparator);
        // The reference has to get there first, which takes up to 200 us.
        Timer::after_millis(1).await;
        on
    }
}

impl Drop for Comparator<'_> {
    fn drop(&mut self) {
        pac::COMP1.csr().write_value(Default::default());
    }
}
