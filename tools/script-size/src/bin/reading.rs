// SPDX-License-Identifier: GPL-3.0-only

//! Only reads a file, and runs nothing: what the reader takes by itself. `src/main.rs` says how to measure it.

#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_script::{Class, Host, Reading, Script};

struct Nobody;

impl Host for Nobody {
    type Function = ();
    type Class = ();
    type Fault = ();
    const CLASSES: &'static [Class<(), ()>] = &[];
}

#[inline(never)]
fn read(memory: &mut [u8], scratch: &mut [u8], file: &[u8]) {
    let Ok(mut script) = Script::<Nobody>::new(memory) else { return };
    let Ok(mut reader) = script.open(b"main.js", scratch, black_box(None)) else { return };
    loop {
        match black_box(script.read(&mut reader, black_box(1000))) {
            Reading::Paused => {}
            Reading::Page(at) => reader.give(file.get(at as usize..).unwrap_or_default()),
            Reading::Done => break,
        }
    }
    black_box(&mut script);
    black_box(&mut reader);
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let (mut memory, mut scratch) = ([0; 4096], [0; 4096]);
    read(black_box(&mut memory), black_box(&mut scratch), black_box(b"print(1)"));
    loop {}
}
