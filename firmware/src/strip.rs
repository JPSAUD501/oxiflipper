// SPDX-License-Identifier: GPL-3.0-only

//! The three SK6805 that a person can put behind the display. Their only wire is the pin of the motor, so a Flipper with
//! them does not vibrate.
//!
//! The core makes the pulses itself, because every timer and every DMA channel that could do it belongs to something that
//! works while the display is lit: a radio, the header, or the speaker. All of them take 0.1 ms, and the tasks wait for so
//! long. The interrupts do not: they are off for one pulse at a time, for less than a microsecond, where upstream has them
//! off for all of it. In between the wire is low, and the LEDs do not mind when that takes longer, up to a limit. When
//! something took longer than that, all of it is sent again.

use core::arch::naked_asm;

use cortex_m::peripheral::DWT;
use embassy_stm32::{gpio::Speed, pac::GPIOA};
use embassy_time::Timer;
use oxiflipper_services::colors::{LIGHTS, Rgb};

use crate::{shared::Motor, turns::Turns};

/// The pin of [`Motor`], 8 of port A, as its register takes it.
const UP: u32 = 1 << 8;
const DOWN: u32 = UP << 16;

/// How long the wire is high for a 0, in cycles of the core at 64 MHz: 0.28 µs. The data sheets of four kinds of SK6805
/// allow 0.2 to 0.4 µs. The chip may take a few cycles more, and never less.
const ZERO: u32 = 18;
/// The same for a 1: 0.69 µs. All four allow 0.65 to 0.75 µs.
const ONE: u32 = 44;
/// When the next pulse is prepared, which takes 17 cycles more at the least. From one to the next they want 1.2 µs, and
/// 0.8 µs of it low after a 0.
const NEXT: u32 = 60;
/// From one pulse to the next, 20 µs. They promise nothing for a wire that is low for longer.
const TOO_LONG: u32 = 20 * 64;

/// Something else would have to interrupt it for long each time.
const TRIES: usize = 5;

/// Says whether they got it. The wire is quiet before and after, so nothing else that uses the pin is taken for a color.
pub async fn send(motor: &Turns<Motor>, lights: [Rgb; LIGHTS]) -> bool {
    let lights = lights.map(|light| u32::from_be_bytes([0, light.green, light.red, light.blue]));
    let mut turn = motor.take().await;
    turn.0.set_low();
    turn.0.set_as_output(Speed::VeryHigh);
    quiet().await;
    for _ in 0..TRIES {
        let is_whole = burst(&lights);
        quiet().await;
        if is_whole {
            return true;
        }
    }
    false
}

/// After it they show what they got, and forget what was cut off. The data sheets ask for 80 µs or 200 µs, by the kind.
async fn quiet() {
    Timer::after_millis(1).await;
}

/// 24 bits for each, the highest first. It is in the RAM, because the core stands still when it reads the flash while a
/// page is erased, and the wire could be high then.
#[inline(never)]
#[unsafe(link_section = ".data.strip")]
fn burst(lights: &[u32; LIGHTS]) -> bool {
    let register = GPIOA.bsrr().as_ptr().cast();
    // CYCCNT comes after the first register.
    let counter = DWT::PTR.cast::<u32>().wrapping_add(1);
    let mut rose = DWT::cycle_count();
    for light in lights {
        for bit in (0..24).rev() {
            let before = rose;
            while DWT::cycle_count().wrapping_sub(before) < NEXT {}
            let early = if light >> bit & 1 == 0 { DOWN } else { 0 };
            // SAFETY: `send` has the turn, and these are its register and its pin.
            rose = unsafe { pulse(early, register, counter) };
            if rose.wrapping_sub(before) > TOO_LONG {
                return false;
            }
        }
    }
    true
}

/// Raises the wire and gives when, by the counter of cycles.
///
/// The register of the pins takes one up by its low half and down by its high half, and a 0 does nothing. So both kinds of
/// pulse are the same instructions, and `early` is what a 0 writes there in the middle to come down before its end. Each
/// `mov` between takes one cycle.
///
/// # Safety
/// The caller has the turn of the motor. The register has to be the one of its port, and `early` nothing or its pin.
#[unsafe(naked)]
#[unsafe(link_section = ".data.strip")]
unsafe extern "C" fn pulse(early: u32, register: *mut u32, counter: *const u32) -> u32 {
    naked_asm!(
        "mrs r12, primask",
        "mov.w r3, #{up}",
        "cpsid i",
        "ldr r2, [r2]",
        "str r3, [r1]",
        "mov.w r3, #{down}",
        ".rept {zero}",
        "mov r0, r0",
        ".endr",
        "str r0, [r1]",
        ".rept {rest}",
        "mov r0, r0",
        ".endr",
        "str r3, [r1]",
        "msr primask, r12",
        "mov r0, r2",
        "bx lr",
        up = const UP,
        down = const DOWN,
        zero = const ZERO - 2,
        rest = const ONE - ZERO - 1,
    )
}
