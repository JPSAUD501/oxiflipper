// SPDX-License-Identifier: GPL-3.0-only

//! The words that are kept through a restart, beside the clock. What they mean is in `crates/rescue`.

use oxiflipper_rescue::{Mode, Notes};
use stm32_metapac::{PWR, RCC, RTC, rtc::regs::Bkpr};

fn wake() {
    RCC.apb1enr1().modify(|w| w.set_rtcapben(true));
    PWR.cr1().modify(|w| w.set_dbp(true));
    while !PWR.cr1().read().dbp() {}
}

fn read(at: usize) -> u32 {
    wake();
    RTC.bkpr(at).read().bkp()
}

fn write(at: usize, word: u32) {
    wake();
    RTC.bkpr(at).write_value(Bkpr(word));
}

/// What was asked for before the restart. It counts once: whatever comes of it, the next start is a usual one.
pub fn take_mode() -> Mode {
    let mode = Mode::read(Mode::WORDS.map(read));
    if mode != Mode::Normal {
        set_mode(Mode::Normal);
    }
    mode
}

pub fn set_mode(mode: Mode) {
    let words = mode.over(Mode::WORDS.map(read));
    for (at, word) in Mode::WORDS.into_iter().zip(words) {
        write(at, word);
    }
}

/// How firmwares from before there was a file that names the package said which one it is: by its number in the folder for
/// them. None for one that is taken back (**Read** in `lib/update_util/update_operation.c`, and the place in
/// `targets/f7/furi_hal/furi_hal_rtc.h`).
pub fn folder_number() -> Option<u32> {
    const WORD: usize = 6;
    const TAKEN_BACK: u32 = i32::MAX as u32;
    Some(read(WORD)).filter(|number| *number < TAKEN_BACK)
}

pub fn notes() -> Notes {
    Notes::read(read(Notes::WORD))
}

pub fn set_notes(notes: Notes) {
    write(Notes::WORD, notes.word());
}
