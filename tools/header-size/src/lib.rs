// SPDX-License-Identifier: GPL-3.0-only

//! Two programs that call everything that the modules on the header and the GPS have for the firmware, so that the linker
//! keeps all of it. They are only measured, and never run. When the firmware uses both, the firmware is what to measure,
//! and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/header-size/Cargo.toml --target-dir target/header-size \
//!     --target thumbv7em-none-eabihf
//! size -A target/header-size/thumbv7em-none-eabihf/release/{expansion,gps}    # .text and .rodata
//! ```
//!
//! `STATE_BYTES` in each is what has to be in memory while it works.

#![no_std]
