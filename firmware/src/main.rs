// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use defmt_rtt as _;

mod areas;
#[expect(dead_code, reason = "no module and no app is opened yet")]
mod arena;
mod bench;
mod beside;
#[expect(dead_code, reason = "no screen and no setting for it yet")]
mod bluetooth;
mod board;
mod bus;
#[expect(dead_code, reason = "no app is opened yet")]
mod cage;
mod calendar;
mod card;
mod clock;
mod crash;
mod display;
mod feedback;
mod flash;
mod gauge;
mod header;
mod held;
mod interface;
mod interrupts;
mod keys;
mod light;
mod log;
#[expect(dead_code, reason = "no job wants the cable yet")]
mod placed;
mod platform;
mod ports;
mod power;
mod radios;
mod random;
mod restart;
mod second_core;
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
#[expect(dead_code, reason = "no command line, script, security key or disk yet")]
mod usb;
mod voice;
mod watch;

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start::start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}
