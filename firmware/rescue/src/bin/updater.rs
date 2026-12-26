// SPDX-License-Identifier: GPL-3.0-only

//! Installs the package that waits on the card. It runs from RAM, so all of our part of the flash can change under it.

#![no_std]
#![no_main]

use core::{cell::RefCell, mem::MaybeUninit};

use cortex_m_rt::{ExceptionFrame, entry, exception};
use oxiflipper_design::Color;
use oxiflipper_firmware_rescue::{
    Chip, Keys, Slot,
    clock::{self, wait},
    has_card, jump, kept,
    light::{self, Light},
    open_slot, options, radios,
};
use oxiflipper_rescue::{Flash, Journal, Mode, Notes, State};
use oxiflipper_storage::{Storage, sd::Card};
use oxiflipper_update::{Device, End, Step, Workspace, run};

// Upstream keeps programs out of some addresses, and starts this one like that. This turns it off, before `cortex-m-rt`
// fills the memory.
core::arch::global_asm!(
    ".pushsection .text.__pre_init, \"ax\"",
    ".global __pre_init",
    ".type __pre_init, %function",
    ".thumb_func",
    "__pre_init:",
    "movw r0, #0xed94",
    "movt r0, #0xe000",
    "movs r1, #0",
    "str r1, [r0]",
    "dsb",
    "isb",
    "bx lr",
    ".popsection",
);

type Files = Storage<Card<Slot>>;

#[entry]
fn main() -> ! {
    static mut WORK: Workspace = Workspace::new();
    static mut FILES: MaybeUninit<Files> = MaybeUninit::uninit();

    clock::run_at_64();
    // Another firmware can have started this without it.
    radios::stop();
    WORK.prepare();
    // What the firmware of before said does not count for the next one. And whatever comes now, it is not asked for again.
    kept::set_notes(Notes::default());
    kept::take_mode();
    Keys::listen();
    open_slot();
    let files = new_files(FILES);
    let mut chip = Chip::take();
    let device = Device { target: 7, end: chip.end(), options: options(), radio: None };
    let light = RefCell::new(Light::start());
    let show = |color| light.borrow_mut().show(Some(color));
    loop {
        show(Color::Purple);
        // White while a loss of power would matter most, and purple for the rest.
        let mut last = Step::Package;
        let mut tell = |step, _| {
            if step != last {
                last = step;
                show(if step == Step::Write { Color::White } else { Color::Purple });
            }
        };
        match run(files, &mut chip, &device, jump::myself(), WORK, &mut tell) {
            Ok(End::Ours(None)) => jump::restart(Mode::Normal),
            Ok(End::Ours(Some(_))) => {
                show(Color::Red);
                wait(2_000_000);
                jump::restart(Mode::Normal);
            }
            Ok(End::Other) => jump::restart(Mode::AfterUpdate),
            Err(_) => {
                show(Color::Red);
                wait(2_000_000);
                if !matches!(Journal::read(&mut chip).state(), State::Writing(_)) {
                    // The firmware of before is still there, and can say what went wrong.
                    jump::restart(Mode::Normal);
                }
                wait_for_another_try();
            }
        }
    }
}

/// Apart, so that what is moved from the stack is not on it any more when the work begins.
#[inline(never)]
fn new_files(place: &'static mut MaybeUninit<Files>) -> &'static mut Files {
    place.write(Storage::new(Card::new(Slot)))
}

/// There is no firmware now, so this stays, and goes on when the card comes back or when the person presses OK.
fn wait_for_another_try() {
    let mut had_card = has_card();
    loop {
        wait(20_000);
        let (keys, has_card) = (Keys::read(), has_card());
        if keys.ok || has_card && !had_card {
            return;
        }
        if keys.back {
            light::turn_off();
        }
        had_card = has_card;
    }
}

/// The journal knows how far it was, so to start again is always safe.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    jump::restart(Mode::Normal)
}

#[exception]
unsafe fn HardFault(_: &ExceptionFrame) -> ! {
    jump::restart(Mode::Normal)
}
