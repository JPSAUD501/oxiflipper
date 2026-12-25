// SPDX-License-Identifier: GPL-3.0-only

//! One crate of the device and nothing else, for `cargo budget` to measure. It never runs. `BUDGET_CRATE` names the
//! crate while this compiles, and without a name it is what every program has.

#![no_std]
#![no_main]

use core::hint::black_box;

use cortex_m::asm;
use defmt_rtt as _;
// For its vector table, which cortex-m-rt expects from whoever knows the chip.
use embassy_stm32 as _;
use panic_probe as _;

const CALL: fn() = oxiflipper_everything::only(match option_env!("BUDGET_CRATE") {
    Some(name) => name,
    None => "",
});

#[cortex_m_rt::entry]
fn main() -> ! {
    black_box(CALL)();
    loop {
        asm::wfi();
    }
}
