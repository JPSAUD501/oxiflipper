// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;
use core::pin::pin;
use core::task::{Context, Poll, Waker};

use oxiflipper_signal::{Crc, Encoder, Level, Pulse, Repeat, Source, bits};
use proptest::prelude::*;

/// The results that the catalog of CRCs gives for "123456789", so that a protocol can take its numbers from there.
#[test]
fn checksums_agree_with_the_catalog() {
    let crc = |width, polynomial, start, is_reflected, flip| {
        Crc { width, polynomial, start, is_reflected, flip }.of(b"123456789")
    };
    assert_eq!(crc(4, 0x3, 0x0, true, 0x0), 0x7, "CRC-4/G-704");
    assert_eq!(crc(7, 0x09, 0x00, false, 0x00), 0x75, "CRC-7/MMC");
    assert_eq!(crc(8, 0x07, 0x00, false, 0x00), 0xF4, "CRC-8/SMBUS");
    assert_eq!(crc(8, 0x31, 0x00, true, 0x00), 0xA1, "CRC-8/MAXIM-DOW, for iButton");
    assert_eq!(crc(16, 0x1021, 0x0000, false, 0x0000), 0x31C3, "CRC-16/XMODEM, for FDX-B");
    assert_eq!(crc(16, 0x1021, 0xC6C6, true, 0x0000), 0xBF05, "CRC-16/ISO-IEC-14443-3-A");
    assert_eq!(crc(16, 0x1021, 0xFFFF, true, 0xFFFF), 0x906E, "CRC-16/IBM-SDLC, for ISO 14443-3 B");
    assert_eq!(crc(16, 0x8005, 0xFFFF, true, 0x0000), 0x4B37, "CRC-16/MODBUS");
}

/// Its first time is one long pulse, and every other is a short one.
struct Doorbell(Option<Pulse>);

impl Iterator for Doorbell {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        self.0.take()
    }
}

impl Encoder for Doorbell {
    fn again(&mut self) {
        self.0 = Some(Pulse::high(1));
    }
}

#[test]
fn a_code_goes_out_often_enough_and_ends_whole() {
    let sent = |least, mut wanted: u32| {
        let is_wanted = move || {
            let is_wanted = wanted > 0;
            wanted = wanted.saturating_sub(1);
            is_wanted
        };
        Repeat::new(Doorbell(Some(Pulse::high(9))), least, is_wanted).map(Pulse::length).collect::<Vec<_>>()
    };
    assert_eq!(sent(1, 0), [9]);
    assert_eq!(sent(3, 0), [9, 1, 1]);
    assert_eq!(sent(2, 2), [9, 1, 1, 1]);
}

#[test]
fn a_source_gives_all_of_it_in_pieces() {
    let mut source = (1..=5).map(Pulse::low);
    let mut place = [Pulse::low(0); 2];
    let mut lengths = Vec::new();
    loop {
        let filled = pin!(source.fill(&mut place)).poll(&mut Context::from_waker(Waker::noop()));
        let Poll::Ready(Ok(count)) = filled else { panic!("an encoder never waits") };
        if count == 0 {
            break;
        }
        lengths.extend(place[..count].iter().map(|pulse| pulse.length()));
    }
    assert_eq!(lengths, [1, 2, 3, 4, 5]);
}

proptest! {
    #[test]
    fn a_field_is_read_where_it_was_written(
        before: [u8; 12],
        from in 0usize..32,
        count in 0u32..=64,
        number: u64,
    ) {
        let mut bytes = before;
        bits::write(&mut bytes, from, count, number);
        let number = if count == 64 { number } else { number & ((1 << count) - 1) };
        prop_assert_eq!(bits::read(&bytes, from, count), number);

        let is_field = |at: usize| (from..from + count as usize).contains(&at);
        for at in (0..96).filter(|at| !is_field(*at)) {
            prop_assert_eq!(bits::read(&bytes, at, 1), bits::read(&before, at, 1), "bit {} beside it", at);
        }

        let turned = (0..count).fold(0, |turned, at| turned << 1 | number >> at & 1);
        prop_assert_eq!(bits::reversed(number, count), turned);
    }

    #[test]
    fn a_pulse_keeps_its_level_and_length(length in 0..=Pulse::LONGEST) {
        for level in [Level::Low, Level::High] {
            let pulse = Pulse::new(level, length);
            prop_assert_eq!((pulse.level(), pulse.length()), (level, length));
        }
    }
}
