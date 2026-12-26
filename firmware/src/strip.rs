// SPDX-License-Identifier: GPL-3.0-only

//! The three SK6805 that a person can put behind the display. Their only wire is the pin of the motor, so a Flipper with
//! them does not vibrate.
//!
//! A bit is a short or a long time high, and the time low after it can be longer. So the interrupts are only off while the
//! pin is high, for less than a microsecond, and not for all of the 100 µs as in upstream. The LEDs take it for the end
//! when the pin stays low for too long, and then all of it is sent again.

use cortex_m::{interrupt, peripheral::DWT};
use embassy_stm32::gpio::{Flex, Speed};
use embassy_time::Timer;
use oxiflipper_services::colors::{LIGHTS, Rgb};

use crate::{shared::Motor, turns::Turns};

/// In cycles of the core, at 64 MHz. The first three are from upstream's `lib/drivers/SK6805.c`, which measured 312 ns,
/// 615 ns and 890 ns with them.
const ZERO: u32 = 11;
const ONE: u32 = 30;
const LOW: u32 = 43;
/// The LEDs wait for 80 µs (Read in their data sheet). This is 50 µs.
const TOO_LONG: u32 = 50 * 64;

/// Something else would have to interrupt it for long each time.
const TRIES: usize = 5;

/// Says whether they got it.
pub async fn send(motor: &Turns<Motor>, lights: [Rgb; LIGHTS]) -> bool {
    let mut turn = motor.take().await;
    let pin = &mut turn.0;
    pin.set_low();
    pin.set_as_output(Speed::VeryHigh);
    for _ in 0..TRIES {
        // They forget what was cut off.
        Timer::after_millis(1).await;
        if burst(pin, lights) {
            return true;
        }
    }
    false
}

fn burst(pin: &mut Flex<'static>, lights: [Rgb; LIGHTS]) -> bool {
    let mut low_since = DWT::cycle_count();
    for byte in lights.iter().flat_map(|light| [light.green, light.red, light.blue]) {
        for bit in (0..8).rev() {
            let high = if byte >> bit & 1 == 1 { ONE } else { ZERO };
            let is_in_time = interrupt::free(|_| {
                if DWT::cycle_count().wrapping_sub(low_since) > TOO_LONG {
                    return false;
                }
                pin.set_high();
                wait(DWT::cycle_count(), high);
                pin.set_low();
                low_since = DWT::cycle_count();
                true
            });
            if !is_in_time {
                return false;
            }
            wait(low_since, LOW);
        }
    }
    true
}

#[inline(always)]
fn wait(since: u32, cycles: u32) {
    while DWT::cycle_count().wrapping_sub(since) < cycles {}
}
