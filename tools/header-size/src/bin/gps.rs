// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use core::hint::black_box;
use core::mem::size_of;
use core::panic::PanicInfo;

use oxiflipper_files::Decimal;
use oxiflipper_gps::{Position, Receiver, SPEEDS};

#[unsafe(no_mangle)]
static STATE_BYTES: usize = size_of::<Receiver>();

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let captured = black_box(Position { latitude: Decimal(1), longitude: Decimal(1) });
    let bytes = black_box([0; 64]);
    let mut now = 0;
    let mut receiver = Receiver::new();
    loop {
        now += black_box(1);
        receiver.feed(&bytes, now);
        let here = receiver.here(now);
        black_box((&STATE_BYTES, &SPEEDS, receiver.heard_at(), here));
        if let Some(position) = here.position {
            black_box(position.way_to(&captured));
        }
    }
}
