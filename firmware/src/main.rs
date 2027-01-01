// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

#[cfg(feature = "probe")]
use defmt_rtt as _;

mod areas;
mod arena;
mod bench;
mod beside;
mod bluetooth;
mod board;
mod bus;
mod cage;
mod calendar;
mod card;
mod clock;
mod crash;
#[expect(dead_code, reason = "no job runs yet")]
mod curve;
mod display;
mod feedback;
#[expect(dead_code, reason = "nobody writes it yet")]
mod flash;
mod from_card;
mod gauge;
mod header;
mod held;
mod interface;
mod interrupts;
#[expect(dead_code, reason = "no task runs the jobs yet")]
mod jobs;
mod kept;
mod keys;
mod light;
mod loader;
mod log;
#[path = "../rescue/src/memory.rs"]
mod memory;
#[expect(dead_code, reason = "no task that has one is started yet")]
mod piece;
mod placed;
mod platform;
#[expect(dead_code, reason = "no job runs yet")]
mod ports;
mod power;
#[expect(dead_code, reason = "no job runs yet")]
mod radios;
mod random;
mod restart;
mod rooms;
mod second_core;
mod secrets;
mod semaphore;
mod shared;
mod signals;
#[cfg(not(feature = "probe"))]
mod silent;
mod sleep;
mod slips;
mod speaker;
mod start;
mod strip;
#[expect(dead_code, reason = "no test is opened yet")]
mod tasks;
mod time;
mod trial;
mod turns;
mod urgent;
#[expect(dead_code, reason = "no command line, script, security key or disk yet")]
mod usb;
mod voice;
mod wait_room;
mod watch;

/// What was made with this firmware by `cargo modules` or `cargo bundle`. It knows no part without them.
mod made {
    #![allow(dead_code, reason = "only an example has the files themselves")]
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start::start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}
