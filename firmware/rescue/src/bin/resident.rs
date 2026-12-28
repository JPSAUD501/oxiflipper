// SPDX-License-Identifier: GPL-3.0-only

//! What runs first, every time. `oxiflipper_rescue::start` decides, and this does it.

#![no_std]
#![no_main]

use cortex_m_rt::{ExceptionFrame, entry, exception};
use oxiflipper_design::Color;
use oxiflipper_firmware_rescue::{
    Chip, Keys, Slot,
    clock::{self, wait},
    has_card, jump, kept,
    light::{self, Light},
    open_slot, pins, radios,
};
use oxiflipper_rescue::{
    Disk, Journal, LARGEST_UPDATER, Mode, Notes, Page, Seen, Start, State, find_updater, finish, start,
};
use oxiflipper_storage::sd::Card;
use stm32_metapac::FLASH;

type Room = &'static mut [u8; LARGEST_UPDATER];

#[entry]
fn main() -> ! {
    // The reset left them open, and the rest takes a millisecond and more.
    pins::hold();
    // The chip looks only when it gets power whether its flash is empty. When that was in the middle of an update, and a
    // computer wrote the firmware since, it would still go to ST's bootloader at each reset (**Read** in
    // `HAL_FLASHEx_ForceFlashEmpty` of ST's driver).
    FLASH.acr().modify(|w| w.set_empty(false));
    radios::stop();
    let mode = kept::take_mode();
    let mut light = Light::start();
    if mode == Mode::Rom {
        light.show_recovery();
        jump::run_rom();
    }
    // It has power, and this part runs.
    for color in [Color::Red, Color::Green, Color::Blue] {
        light.show(Some(color));
        wait(33_000);
    }
    // It is only taken here, so it is always there.
    let Some(mut room) = jump::updater_room() else { jump::restart(Mode::Rom) };
    Keys::listen();
    let mut chip = Chip::take();
    let mut journal = Journal::read(&mut chip);
    let mut notes = kept::notes();
    if matches!(journal.state(), State::Trying(_)) && notes.works {
        // If it is not written now, it is at the next start.
        _ = journal.note(&mut chip, State::Settled);
    }
    let state = *journal.state();
    let mut seen = Seen {
        state: &state,
        has_firmware: Page::new(Page::FIRMWARE).is_some_and(|page| page.has_program(&mut chip)),
        wants_recovery: Keys::read().left || mode == Mode::Recovery,
        is_asked: mode == Mode::Update,
        notes,
        has_no_updater: false,
    };
    loop {
        match start(&seen) {
            Start::Updater => {
                room = update(&state, room);
                seen.has_no_updater = true;
            }
            Start::Firmware => {
                light.show(Some(Color::Green));
                notes = Notes { starts: notes.starts.saturating_add(1), works: false };
                kept::set_notes(if matches!(state, State::Trying(_)) { notes } else { Notes::default() });
                drop(chip);
                jump::run_firmware();
            }
            Start::Recovery => recover(&state, room, light),
        }
    }
}

/// Only comes back when the card has no updater.
fn update(state: &State, room: Room) -> Room {
    clock::run_at_16();
    if has_card() {
        open_slot();
        let found = finish(async {
            let mut disk = Disk::mount(Card::new(Slot)).await?;
            find_updater(&mut disk, state, room).await
        });
        if found.is_ok() {
            jump::run_updater(room);
        }
    }
    room
}

/// How long the recovery waits for a key before it saves the battery.
const PATIENCE: u32 = 10 * 60 * 1000 / TICK;
/// In milliseconds.
const TICK: u32 = 20;

/// White and blue by turns wait for the person: OK installs what is on the card, Left is for a computer, and Back turns
/// the device off.
fn recover(state: &State, mut room: Room, mut light: Light) -> ! {
    clock::run_at_16();
    light.show_recovery();
    // The key that led here is still down.
    let mut is_let_go = false;
    let mut had_card = has_card();
    for _ in 0..PATIENCE {
        wait(TICK * 1000);
        let keys = Keys::read();
        is_let_go |= keys == Keys::default();
        if !is_let_go {
            continue;
        }
        let has_card = has_card();
        let is_new = has_card && !had_card;
        had_card = has_card;
        // Without a firmware there is nothing else that a card can be put in for.
        if keys.ok || is_new && matches!(state, State::Writing(_)) {
            light.end_recovery();
            light.show(Some(Color::Purple));
            room = update(state, room);
            light.show(Some(Color::Red));
            wait(1_000_000);
            light.show_recovery();
        } else if keys.left {
            jump::restart(Mode::Rom);
        } else if keys.back {
            break;
        }
    }
    light.end_recovery();
    light.show(None);
    light::turn_off();
    // It is on a cable.
    jump::restart(Mode::Normal)
}

/// Nothing here should ever get to this. If it does, a computer is the way out that needs the least.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    jump::restart(Mode::Rom)
}

#[exception]
unsafe fn HardFault(_: &ExceptionFrame) -> ! {
    jump::restart(Mode::Rom)
}
