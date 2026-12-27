// SPDX-License-Identifier: GPL-3.0-only

//! Counts the instructions that hearing a pulse takes while every protocol listens at once, once with the engine at hand
//! and once through the port, as a part of the area has it. It runs in
//! the emulator, so it says how one version compares with another, and not how long the chip takes.
//!
//! ```sh
//! export RUSTFLAGS="-C target-cpu=cortex-m4 -C link-arg=-Tlink.ld"
//! cargo build --locked --release --manifest-path tools/subghz-count/Cargo.toml --target-dir target/subghz-count \
//!     --target thumbv7em-none-eabihf
//! ~/.cache/oxiflipper/emulator/build/qemu/qemu-system-arm -M flipper-zero -icount shift=6 -semihosting \
//!     -display none -serial none -audio none -monitor none \
//!     -kernel target/subghz-count/thumbv7em-none-eabihf/release/subghz-count
//! ```

#![no_std]
#![no_main]

use core::arch::asm;
use core::fmt::{self, Write};
use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_signal::{Level, Pulse};
use oxiflipper_subghz::{Codes, Engine, Selection};

const PULSES: u32 = 10_000;

/// The timer of the core. It counts down, and has 24 bits.
mod timer {
    const CONTROL: *mut u32 = 0xE000_E010_usize as _;
    const RELOAD: *mut u32 = 0xE000_E014_usize as _;
    const VALUE: *mut u32 = 0xE000_E018_usize as _;
    const MOST: u32 = 0xFF_FFFF;

    pub fn start() {
        // SAFETY: every Cortex-M4 has these registers there, and nothing else here uses them.
        unsafe {
            RELOAD.write_volatile(MOST);
            VALUE.write_volatile(0);
            CONTROL.write_volatile(0b101);
        }
    }

    pub fn ticks_of(work: impl FnOnce()) -> u32 {
        // SAFETY: as above.
        let now = || unsafe { VALUE.read_volatile() };
        let start = now();
        work();
        start.wrapping_sub(now()) & MOST
    }
}

/// Asks the emulator for something.
fn ask(what: u32, with: u32) {
    // SAFETY: the emulator answers this instruction, and only reads the byte that `with` points at.
    unsafe { asm!("bkpt 0xAB", inout("r0") what => _, in("r1") with) }
}

struct Terminal;

impl Write for Terminal {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.bytes().for_each(|byte| ask(0x03, &raw const byte as u32));
        Ok(())
    }
}

/// Pulses of any length, one after the other.
fn noise() -> impl Iterator<Item = Pulse> {
    let mut number = 0x2545_F491_u32;
    let lengths = core::iter::repeat_with(move || {
        number ^= number << 13;
        number ^= number >> 17;
        number ^= number << 5;
        30 + number % 1500
    });
    lengths.zip([Level::High, Level::Low].into_iter().cycle()).map(|(length, level)| Pulse::new(level, length))
}

/// A CAME remote of 12 bits whose button is held.
fn held() -> impl Iterator<Item = Pulse> {
    let bits = (0..12).rev().flat_map(|bit| {
        let [low, high] = if 0x6B1 >> bit & 1 == 1 { [640, 320] } else { [320, 640] };
        [Pulse::low(low), Pulse::high(high)]
    });
    [Pulse::low(15_040), Pulse::high(320)].into_iter().chain(bits).cycle()
}

/// How many ticks 200,000 instructions take.
struct Scale(u32);

impl Scale {
    fn measure() -> Self {
        // SAFETY: it only counts down in a register of its own.
        Self(timer::ticks_of(|| unsafe { asm!("2: subs {0}, #1", "bne 2b", inout(reg) 100_000_u32 => _) }))
    }

    fn instructions(&self, ticks: u64) -> u64 {
        ticks * 200_000 / u64::from(self.0)
    }

    /// The compiler knows who answers when `C` is the engine, and not when it is the port.
    fn count<C: Codes + ?Sized>(&self, name: &str, codes: &mut C, pulses: impl Iterator<Item = Pulse>) {
        codes.listen(black_box(Selection::ALL));
        let (mut all, mut most, mut heard) = (0_u64, 0, 0);
        for pulse in pulses.take(PULSES as usize) {
            let mut code = None;
            let took = timer::ticks_of(|| code = black_box(codes.hear(black_box(pulse))));
            all += u64::from(took);
            most = most.max(took);
            heard += u32::from(code.is_some());
        }
        let (mean, most) = (self.instructions(all) / u64::from(PULSES), self.instructions(most.into()));
        writeln!(Terminal, "{name}: {mean} for each pulse, {most} at most, {heard} codes").ok();
    }
}

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    timer::start();
    let scale = Scale::measure();
    let mut engine = Engine::default();
    scale.count("noise, the engine itself", &mut engine, noise());
    scale.count("noise, through the port", black_box::<&mut dyn Codes>(&mut engine), noise());
    scale.count("a CAME that is held, the engine itself", &mut engine, held());
    scale.count("a CAME that is held, through the port", black_box::<&mut dyn Codes>(&mut engine), held());
    ask(0x18, 0x2_0026);
    loop {}
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    writeln!(Terminal, "{info}").ok();
    ask(0x18, 0x2_0023);
    loop {}
}

#[used]
#[unsafe(link_section = ".vectors")]
static RESET: extern "C" fn() -> ! = _start;
