// SPDX-License-Identifier: GPL-3.0-only

//! What the emulator gives: the files of the computer, a timer that counts instructions, and memory.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::arch::asm;
use core::fmt::{self, Write};
use core::panic::PanicInfo;

use linked_list_allocator::LockedHeap;

/// Asks the emulator for something. `with` is a value, or where some words are.
fn ask(what: u32, with: usize) -> u32 {
    let answer;
    // SAFETY: the emulator answers this instruction, and only touches the memory that the words of each question name.
    unsafe { asm!("bkpt 0xAB", inout("r0") what => answer, in("r1") with) }
    answer
}

pub struct Terminal;

impl Write for Terminal {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        text.bytes().for_each(|byte| {
            ask(0x03, (&raw const byte).addr());
        });
        Ok(())
    }
}

/// Reads a whole file. Its path is from where the emulator was started.
pub fn file(path: &str) -> Vec<u8> {
    let name = [path.as_bytes(), b"\0"].concat();
    let file = ask(0x01, [name.as_ptr().addr(), 1, path.len()].as_ptr().addr());
    assert!(file != u32::MAX, "{path} cannot be read");
    let mut bytes = vec![0; ask(0x0C, [file].as_ptr().addr()) as usize];
    let left = ask(0x06, [file as usize, bytes.as_mut_ptr().addr(), bytes.len()].as_ptr().addr());
    assert!(left == 0, "{path} ends too soon");
    ask(0x02, [file].as_ptr().addr());
    bytes
}

/// What the program was started with.
pub fn arguments() -> String {
    let mut bytes = vec![0_u8; 512];
    let mut question = [bytes.as_mut_ptr().addr(), bytes.len()];
    assert!(ask(0x15, question.as_mut_ptr().addr()) == 0, "there are no arguments");
    bytes.truncate(question[1]);
    String::from_utf8_lossy(&bytes).trim_end_matches('\0').into()
}

/// The timer of the core. It counts down, and has 24 bits.
pub mod timer {
    use core::arch::asm;
    use core::sync::atomic::{AtomicU32, Ordering};

    const CONTROL: *mut u32 = 0xE000_E010_usize as _;
    const RELOAD: *mut u32 = 0xE000_E014_usize as _;
    const VALUE: *mut u32 = 0xE000_E018_usize as _;
    const MOST: u32 = 0xFF_FFFF;

    /// How often it went through zero.
    static ROUNDS: AtomicU32 = AtomicU32::new(0);

    pub fn start() {
        // SAFETY: every Cortex-M4 has these registers there, and nothing else here uses them.
        unsafe {
            RELOAD.write_volatile(MOST);
            VALUE.write_volatile(0);
            CONTROL.write_volatile(0b111);
        }
    }

    pub(super) extern "C" fn round() {
        ROUNDS.fetch_add(1, Ordering::Relaxed);
    }

    pub fn now() -> u64 {
        loop {
            let rounds = ROUNDS.load(Ordering::Relaxed);
            // SAFETY: as above.
            let left = unsafe { VALUE.read_volatile() };
            if rounds == ROUNDS.load(Ordering::Relaxed) {
                return u64::from(rounds) * u64::from(MOST + 1) + u64::from(MOST - left);
            }
        }
    }

    /// How long a loop of two instructions takes.
    pub fn ticks_of_instructions(turns: u32) -> u64 {
        let start = now();
        // SAFETY: it only counts down in a register of its own.
        unsafe { asm!("2: subs {0}, #1", "bne 2b", inout(reg) turns => _) };
        now() - start
    }
}

#[global_allocator]
static HEAP: LockedHeap = LockedHeap::empty();

unsafe extern "C" {
    static mut HEAP_START: u8;
    static HEAP_END: u8;
}

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    const VECTORS: *mut u32 = 0xE000_ED08_usize as _;
    const COPROCESSORS: *mut u32 = 0xE000_ED88_usize as _;
    // SAFETY: every Cortex-M4 has these registers there. The table is at the start of the flash, and the unit for fractions
    // is on before anything uses it. The linker script leaves the memory between the two names for this.
    unsafe {
        VECTORS.write_volatile(0x0800_0000);
        COPROCESSORS.write_volatile(0xF << 20);
        asm!("dsb", "isb");
        let start = &raw mut HEAP_START;
        HEAP.lock().init(start, (&raw const HEAP_END).addr() - start.addr());
    }
    timer::start();
    run();
    ask(0x18, 0x2_0026);
    loop {
        core::hint::spin_loop();
    }
}

/// Apart from the start, which must not touch a fraction.
#[inline(never)]
fn run() {
    crate::main();
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    writeln!(Terminal, "{info}").ok();
    ask(0x18, 0x2_0023);
    loop {
        core::hint::spin_loop();
    }
}

extern "C" fn fault() {
    panic!("a fault of the processor");
}

extern "C" fn reset() {
    _start();
}

/// The reset, the thirteen that should not happen, and the timer.
#[used]
#[unsafe(link_section = ".vectors")]
static VECTORS: [extern "C" fn(); 15] = {
    let mut all: [extern "C" fn(); 15] = [fault; 15];
    all[0] = reset;
    all[14] = timer::round;
    all
};
