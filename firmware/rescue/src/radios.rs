// SPDX-License-Identifier: GPL-3.0-only

//! The two radio chips, only to stop them. A restart of the processor does not reach them, so one that was sending when
//! a firmware hung goes on with that (**Read** in the wiring: neither has a pin for a reset).

use stm32_metapac::gpio::vals::Pupdr;

use crate::{
    clock::wait,
    pins::{self, NFC_SELECT, Pin, RADIO_CLOCK, RADIO_IN, RADIO_OUT, SUBGHZ_SELECT},
};

/// What `crates/cc1101` and `crates/st25r3916` do to let each rest, by the numbers of the data sheets.
const ORDERS: [(Pin, &[u8]); 5] = [
    // The CC1101: a reset, which ends any signal, the data pin let go, and sleep.
    (SUBGHZ_SELECT, &[0x30]),
    (SUBGHZ_SELECT, &[0x02, 0x2e]),
    (SUBGHZ_SELECT, &[0x39]),
    // The ST25R3916: the end of everything, and then neither field, receiver nor oscillator.
    (NFC_SELECT, &[0xc2]),
    (NFC_SELECT, &[0x02, 0x00]),
];

/// Ends whatever they do. At the 4 MHz of a start it takes 3 to 4 ms, and 28 to 45 with a CC1101 that never answers, by
/// the instructions that the emulator counted. The pins do not need a peripheral that somebody would have to put back.
pub fn stop() {
    pins::wake();
    for (pin, is_high) in [(SUBGHZ_SELECT, true), (NFC_SELECT, true), (RADIO_CLOCK, false), (RADIO_OUT, false)] {
        pin.drive(is_high);
    }
    RADIO_IN.listen(Pupdr::PullUp);
    for (select, bytes) in ORDERS {
        select.set(false);
        wait(1);
        if select == SUBGHZ_SELECT {
            wait_until_ready();
        }
        for byte in bytes {
            send(*byte);
        }
        select.set(true);
        wait(1);
    }
}

/// The CC1101 pulls the wire low when its crystal runs, 150 µs after it was woken. One that does not after many times
/// that is told all the same: 2 ms are the least, and a slow clock makes them more.
fn wait_until_ready() {
    for _ in 0..200 {
        if !RADIO_IN.is_high() {
            return;
        }
        wait(10);
    }
}

/// One chip looks at the wire when the clock rises and the other when it falls, so each bit is there for both.
fn send(byte: u8) {
    for bit in (0..8).rev() {
        RADIO_OUT.set(byte >> bit & 1 == 1);
        wait(1);
        RADIO_CLOCK.set(true);
        wait(1);
        RADIO_CLOCK.set(false);
        wait(1);
    }
}
