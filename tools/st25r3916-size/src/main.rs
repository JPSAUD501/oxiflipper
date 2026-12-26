// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that the driver of the NFC chip can do, so that the linker keeps all of it. It is only measured, and
//! never runs. When the firmware uses the driver, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/st25r3916-size/Cargo.toml --target-dir target/st25r3916-size \
//!     --target thumbv7em-none-eabihf      # and --no-default-features --features reader for a part of it
//! size -A target/st25r3916-size/thumbv7em-none-eabihf/release/st25r3916-size    # .text and .rodata
//! arm-none-eabi-objdump -d target/st25r3916-size/thumbv7em-none-eabihf/release/st25r3916-size \
//!     | grep -B4 'bl.*size_of'            # the number that each `size_of_…` is called with: start, radio, watch, reader, card
//! ```
//!
//! Less what is left without any feature, that is the driver. The doors to the board are empty here, so what the board
//! needs for them is not in it.

#![no_std]
#![no_main]

#[cfg(feature = "start")]
mod driver;

use core::panic::PanicInfo;

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    #[cfg(feature = "start")]
    driver::call_all();
    loop {}
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    loop {}
}
