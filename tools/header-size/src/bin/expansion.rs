// SPDX-License-Identifier: GPL-3.0-only

//! The Flipper's side only: the module's side is for tests, and for whoever builds a module.

#![no_std]
#![no_main]

use core::hint::black_box;
use core::mem::size_of;
use core::panic::PanicInfo;

use oxiflipper_expansion::{Host, Port};

#[unsafe(no_mangle)]
static STATE_BYTES: usize = size_of::<Host>();

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let bytes = black_box([0; 64]);
    let mut now = 0;
    let mut host = Host::new(Port::from_momentum(&bytes));
    loop {
        now += black_box(1);
        host.called(now);
        host.tick(now);
        black_box((&STATE_BYTES, host.feed(&bytes, now), host.wakes_at(), host.is_connected()));
        if black_box(false) {
            host.line_error(now);
            host.session_over(now);
            host.lend(now);
            host.take_back();
            host.listen(black_box(None), now);
        }
        host.opened(black_box(true), now);
        black_box(host.heard());
        host.took(black_box(1), now);
        host.say(now, |room| {
            black_box(room);
            black_box(1)
        });
        while let Some(order) = host.next(now) {
            black_box(order);
        }
    }
}
