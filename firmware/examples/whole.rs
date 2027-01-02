// SPDX-License-Identifier: GPL-3.0-only

//! All that the finished firmware will have, in one program, so that its size is known before it is finished. `cargo budget
//! --whole` links it and compares it with `firmware/whole.json`.
//!
//! Nobody runs it. It starts what `src/start.rs` starts, with a shell of all areas, and gives each job the ports of the
//! device. Where the firmware does not say yet who gives something to whom, [`handed`] stands for it: the code on both
//! sides is in the program, and what joins them is not.

#![no_std]
#![no_main]
#![allow(
    dead_code,
    unused_macros,
    unfulfilled_lint_expectations,
    reason = "it takes the files of the firmware as they are"
)]

use core::{hint::black_box, ptr::NonNull};

#[cfg(feature = "apps")]
#[path = "whole/apps.rs"]
mod apps;
#[path = "whole/areas.rs"]
mod areas;
#[path = "../src/arena.rs"]
mod arena;
#[path = "whole/at_cable.rs"]
mod at_cable;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/beside.rs"]
mod beside;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/crash.rs"]
mod crash;
#[path = "../src/curve/mod.rs"]
mod curve;
#[path = "whole/cut.rs"]
mod cut;
#[path = "whole/diagnostics.rs"]
mod diagnostics;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/jobs/dolphin.rs"]
mod dolphin;
#[cfg(feature = "apps")]
#[path = "whole/drivers.rs"]
mod drivers;
#[cfg(feature = "scripts")]
#[path = "../src/engine.rs"]
mod engine;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "whole/interface.rs"]
mod interface;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../rescue/src/memory.rs"]
mod memory;
#[path = "whole/people.rs"]
mod people;
#[path = "../src/piece.rs"]
mod piece;
#[path = "whole/pieces.rs"]
mod pieces;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod answers;
    pub mod app;
    pub mod at_cable;
    pub mod beacon;
    pub mod cable;
    pub mod card;
    pub mod chosen;
    pub mod comfort;
    pub mod commands;
    pub mod condition;
    pub mod console;
    pub mod ending;
    pub mod factory_keys;
    pub mod guise;
    pub mod home;
    #[path = "../../examples/whole/jobs.rs"]
    pub mod jobs;
    pub mod link;
    pub mod lock;
    pub mod minutes;
    pub mod notices;
    pub mod plug;
    pub mod presence;
    pub mod region;
    pub mod roles;
    pub mod rooms;
    #[cfg(feature = "apps")]
    #[path = "../../examples/whole/seldom.rs"]
    pub mod seldom;
    #[cfg(not(feature = "apps"))]
    pub mod seldom;
    pub mod sets;
    pub mod settings;
    pub mod theme;
    pub mod trash;
}
#[path = "../src/ports"]
mod ports {
    pub mod antenna;
    pub mod app_air;
    pub mod app_bluetooth;
    pub mod app_cable;
    pub mod app_cards;
    pub mod app_nfc;
    pub mod app_secrets;
    pub mod app_wires;
    pub mod backlight;
    pub mod battery;
    pub mod beacons;
    pub mod bench;
    pub mod bridge;
    pub mod built;
    pub mod buzzer;
    pub mod card_reader;
    pub mod cipher;
    pub mod clock;
    pub mod codes;
    pub mod coil;
    pub mod contact;
    pub mod curve;
    pub mod device;
    pub mod disk;
    pub mod ear;
    pub mod ears;
    pub mod emitter;
    pub mod files;
    pub mod given;
    pub mod gps;
    pub mod key_cable;
    pub mod key_pins;
    pub mod keyboard;
    pub mod links;
    pub mod log;
    pub mod machine;
    pub mod makers;
    pub mod mods;
    pub mod modules;
    pub mod near;
    pub mod nothing;
    pub mod offer;
    pub mod person;
    pub mod pins;
    pub mod power;
    pub mod radio;
    pub mod radio_desk;
    pub mod random;
    pub mod reader;
    pub mod serial_ear;
    pub mod store;
    pub mod tester;
    pub mod update;
    pub mod wires;
}
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/rooms.rs"]
mod rooms;
#[cfg(feature = "scripts")]
#[path = "whole/scripts.rs"]
mod scripts;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/secrets.rs"]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
mod shared;
#[path = "../src/signals/mod.rs"]
mod signals;
#[path = "../src/silent.rs"]
mod silent;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/slips.rs"]
mod slips;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/start.rs"]
mod start;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/tasks.rs"]
mod tasks;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/trial.rs"]
mod trial;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/voice.rs"]
mod voice;
#[path = "../src/wait_room.rs"]
mod wait_room;
#[path = "../src/watch.rs"]
mod watch;
#[path = "whole/works.rs"]
mod works;

/// What was made with this firmware by `cargo modules` or `cargo bundle`. Without them the linker takes away what looks for
/// a part.
mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

/// Something that the firmware has no owner for yet. The compiler does not see that there is none, so what is done with it
/// stays in the program. Whoever runs that ends up in a panic.
fn handed<T>() -> T {
    let place = black_box(None::<NonNull<T>>);
    // SAFETY: there is never a place, so nothing is read.
    unsafe { defmt::unwrap!(place).read() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start::start();
    cut::ask();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}
