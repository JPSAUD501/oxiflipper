// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use defmt_rtt as _;

mod areas;
mod arena;
mod bench;
mod beside;
#[expect(dead_code, reason = "no screen and no setting for it yet")]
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
mod log;
mod placed;
mod platform;
#[expect(dead_code, reason = "no job runs yet")]
mod ports;
mod power;
#[expect(dead_code, reason = "no job runs yet")]
mod radios;
#[expect(dead_code, reason = "nobody keeps the pairings yet")]
mod random;
mod restart;
mod rooms;
#[expect(dead_code, reason = "nobody writes the flash or keeps the pairings yet")]
mod second_core;
#[expect(dead_code, reason = "nobody opens a file with these keys yet")]
mod secrets;
mod semaphore;
mod shared;
mod signals;
mod sleep;
mod speaker;
mod start;
mod strip;
mod time;
mod trial;
mod turns;
mod urgent;
#[expect(dead_code, reason = "no command line, script, security key or disk yet")]
mod usb;
mod voice;
mod wait_room;
mod watch;

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start::start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}
