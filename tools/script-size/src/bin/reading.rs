// SPDX-License-Identifier: GPL-3.0-only

//! Only reads a file, and runs nothing: what the reader takes by itself. `src/main.rs` says how to measure it.

#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_script::{Classes, File, JavaScript, Reading, Script};

#[inline(never)]
fn read(memory: &mut [u8], scratch: &mut [u8], source: &[u8]) -> Option<()> {
    let classes = Classes::new(&[]);
    let script = Script::new(memory, &classes).ok()?;
    let mut file = File::<JavaScript>::open(script.pause(), b"main.js", scratch, black_box(None))?;
    loop {
        match black_box(file.read(black_box(1000))) {
            Reading::Paused => {}
            Reading::Page(at) => file.give(source.get(at as usize..).unwrap_or_default()),
            Reading::Done => break,
        }
    }
    black_box(file.close());
    Some(())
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
