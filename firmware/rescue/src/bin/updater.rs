// SPDX-License-Identifier: GPL-3.0-only

//! Installs the package that waits on the card. It runs from RAM, so all of our part of the flash can change under it.

#![no_std]
#![no_main]

use core::mem::MaybeUninit;

use cortex_m_rt::{ExceptionFrame, entry, exception};
use oxiflipper_design::{Color, Frame};
use oxiflipper_firmware_rescue::{
    Chip, Display, Keys, Slot,
    clock::{self, wait},
    has_card, jump, kept,
    light::{self, Light},
    open_slot, options,
};
use oxiflipper_rescue::{Flash, Journal, Mode, Notes, State, finish};
use oxiflipper_storage::{Storage, sd::Card};
use oxiflipper_update::{Device, End, Shown, Step, Viewer, Workspace, run};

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

#[entry]
fn main() -> ! {
    static mut WORK: Workspace = Workspace::new();
    static mut FILES: MaybeUninit<Storage<Card<Slot>>> = MaybeUninit::uninit();

    clock::run_at_64();
    // What the firmware of before said does not count for the next one. And whatever comes now, it is not asked for again.
    kept::set_notes(Notes::default());
    kept::take_mode();
    Keys::listen();
    open_slot();
    let files = FILES.write(Storage::new(Card::new(Slot)));
    let mut chip = Chip::take();
    let device = Device { target: 7, end: chip.end(), options: options(), radio: None };
    let mut face = Face::start();
    loop {
        // Who comes from another firmware did not say how they have the device.
        if finish(files.mount()).is_ok() {
            face.viewer = Viewer::read(files);
        }
        face.shown = None;
        // White while a loss of power would matter most, and purple for the rest.
        let mut tell = |step, percent| {
            let color = if step == Step::Write { Color::White } else { Color::Purple };
            face.show(color, Shown::going(step, percent));
        };
        match run(files, &mut chip, &device, jump::myself(), WORK, &mut tell) {
            Ok(End::Ours(None)) => jump::restart(Mode::Normal),
            Ok(End::Ours(Some(_))) => {
                face.shine(Color::Red);
                wait(2_000_000);
                jump::restart(Mode::Normal);
            }
            Ok(End::Other) => jump::restart(Mode::AfterUpdate),
            Err(problem) => {
                if !matches!(Journal::read(&mut chip).state(), State::Writing(_)) {
                    // The firmware of before is still there, and can say what went wrong.
                    face.shine(Color::Red);
                    wait(2_000_000);
                    jump::restart(Mode::Normal);
                }
                face.show(Color::Red, if has_card() { Shown::Failed(problem) } else { Shown::NoCard });
                wait_for_another_try();
            }
        }
    }
}

/// All that it says: the display, and the light for whoever looks at the device from far.
struct Face {
    display: Display,
    light: Light,
    color: Option<Color>,
    shown: Option<Shown>,
    viewer: Viewer,
}

impl Face {
    fn start() -> Self {
        let mut light = Light::start();
        let display = Display::start();
        light.show_display();
        Self { display, light, color: None, shown: None, viewer: Viewer::UNKNOWN }
    }

    fn shine(&mut self, color: Color) {
        if self.color != Some(color) {
            self.color = Some(color);
            self.light.show(self.color);
        }
    }

    fn show(&mut self, color: Color, shown: Shown) {
        self.shine(color);
        // To write goes there and back between its steps, and what is done stays done.
        if let (Some(Shown::Going(before)), Shown::Going(now)) = (self.shown, shown)
            && now <= before
        {
            return;
        }
        self.shown = Some(shown);
        let mut frame = Frame::new();
        shown.draw(self.viewer, &mut frame);
        self.display.show(&frame);
    }
}

/// There is no firmware now, so this stays, and goes on when the card comes back or when the person presses OK. Nobody
/// came for ten minutes: then it goes on when the device is on again.
fn wait_for_another_try() {
    const PAUSE: u32 = 20_000;
    const PATIENCE: u32 = 600_000_000 / PAUSE;
    let mut had_card = has_card();
    for turn in 1.. {
        wait(PAUSE);
        let (keys, has_card) = (Keys::read(), has_card());
        if keys.ok || has_card && !had_card {
            return;
        }
        if keys.back || turn % PATIENCE == 0 {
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
