// SPDX-License-Identifier: GPL-3.0-only

//! What the driver writes into the chip and reads out of it. The numbers from upstream name their place in it.

use oxiflipper_header::{Duty, Factory, Line, Moment, Parity, Pin, Pulses, Scale, Stop, Unfit};
use proptest::prelude::*;

const CLOCK: u32 = 64_000_000;

/// The names are those of `gpio_pins` in upstream's furi_hal_resources.c, which finds them in any case.
#[test]
fn a_pin_is_found_by_its_number_and_by_both_names() {
    for (text, pin) in [("2", Pin::A7), ("pa7", Pin::A7), ("A7", Pin::A7), ("PB14", Pin::OneWire), ("tx", Pin::Tx)] {
        assert_eq!(Pin::find(text), Some(pin), "{text}");
    }
    // Power, ground, a pin of the keys, and nothing.
    for text in ["1", "8", "9", "PC6", ""] {
        assert_eq!(Pin::find(text), None, "{text}");
    }
}

/// The emulator, which knows nothing of us, reads 230215 baud out of the port of upstream's log. It cuts what is 230215.8.
#[test]
fn a_speed_is_what_upstream_makes_of_it() {
    let line = Line::at(230_400).for_usart(CLOCK).expect("a usual speed");
    assert_eq!((line.prescaler, line.divider, line.speed), (0, 278, 230_216));
}

#[test]
fn a_port_takes_the_formats_that_fit_in_it() {
    let line = |bits, parity, stop| Line { speed: 9_600, bits, parity, stop };
    for (bits, parity, length, mask) in [
        (8, Parity::None, 0b00, 0xff),
        (7, Parity::Even, 0b00, 0x7f),
        (8, Parity::Odd, 0b01, 0xff),
        (9, Parity::None, 0b01, 0xff),
        (7, Parity::None, 0b10, 0x7f),
        (6, Parity::Odd, 0b10, 0x3f),
    ] {
        let registers = line(bits, parity, Stop::Two).for_low_power(CLOCK).expect("a format that fits");
        assert_eq!((registers.length, registers.mask), (length, mask), "{bits} {parity:?}");
    }
    for (bits, parity) in [(6, Parity::None), (9, Parity::Even), (5, Parity::Odd), (255, Parity::Odd)] {
        assert_eq!(line(bits, parity, Stop::One).for_usart(CLOCK), Err(Unfit::Format), "{bits} {parity:?}");
    }
    assert_eq!(line(8, Parity::None, Stop::Half).for_low_power(CLOCK), Err(Unfit::Format));
}

/// The emulator's converter is an ideal one, and its README has these two.
#[test]
fn steps_are_volts_of_the_scale() {
    assert_eq!(Scale::Fine.millivolts(2_500), 1_250);
    assert_eq!(Scale::Wide.millivolts(2_048), 1_250);
    assert_eq!(Scale::Fine.millivolts(4_095), 2_048);
}

/// As ST's `__LL_ADC_CALC_TEMPERATURE` and `__LL_ADC_CALC_VREFANALOG_VOLTAGE` count, with values that a chip can have.
#[test]
fn the_factory_says_how_warm_and_how_right() {
    let factory = Factory { reference: 1_378, cold: 1_036, hot: 1_379 };
    // What 3 V make of a step is 3 / 2.5 steps with the wide scale.
    assert_eq!(factory.heat(1_243, Scale::Wide), Some(300));
    assert_eq!(factory.heat(1_655, Scale::Wide), Some(1_300));
    assert_eq!(factory.compares_with(2_422), Some(2_048));

    let unmeasured = Factory { reference: u16::MAX, cold: u16::MAX, hot: u16::MAX };
    assert_eq!((unmeasured.compares_with(2_422), unmeasured.heat(1_243, Scale::Wide)), (None, None));
    assert_eq!(factory.compares_with(0), None);
}

proptest! {
    /// The other side takes up to about 4 % of difference, and has some of its own.
    #[test]
    fn every_speed_comes_out_close(speed in Line::SPEEDS) {
        for registers in [Line::at(speed).for_usart(CLOCK), Line::at(speed).for_low_power(CLOCK)] {
            let real = registers.expect("a speed that it has").speed;
            let limit = if speed <= 1_000_000 { speed / 100 } else { speed / 25 };
            prop_assert!(real.abs_diff(speed) <= limit, "{real} for {speed}");
        }
    }

    /// To the nearest tick of the timer, and never none when there have to be some.
    #[test]
    fn pulses_come_out_as_asked(
        hertz in prop_oneof![1..=200_000_u32, 1..=Pulses::FASTEST], percent in 0..=100_u8,
    ) {
        let duty = Duty::percent(percent).expect("not more than all");
        for pulses in [Pulses::on_a7(hertz, duty), Pulses::on_a4(hertz, duty)] {
            let pulses = pulses.expect("a frequency that it has");
            prop_assert!((2..=1 << 16).contains(&pulses.period) && pulses.high <= pulses.period);
            prop_assert_eq!(pulses.stands_still(), matches!(percent, 0 | 100));
            let ticks = f64::from(pulses.beat.hertz()) / f64::from(pulses.divider) / f64::from(hertz);
            prop_assert!((f64::from(pulses.period) - ticks).abs() <= 0.5, "{pulses:?}");
            let high = f64::from(pulses.period) * f64::from(percent) / 100.0;
            prop_assert!((f64::from(pulses.high) - high).abs() <= 1.0, "{pulses:?}");
            prop_assert!(pulses.period >= 4_000 || pulses.divider == 1, "{pulses:?} could be finer");
        }
    }

    /// The two crystals drift apart by up to 100 parts in a million, and a tick is not a whole number of beats.
    #[test]
    fn a_time_is_exact_however_long_it_is(
        start in any::<u32>(), first in 0..1_000_000_u64, passed in 0..64 * 3_600 * 1_000_000_u64, drift in -100..100_i64,
    ) {
        let ticks = (i128::from(passed) * 32_768 / 64_000_000) as i64;
        let earlier = Moment { ticks: first, beats: start };
        let later = Moment {
            ticks: first + (ticks + ticks * drift / 1_000_000) as u64,
            beats: start.wrapping_add(passed as u32),
        };
        prop_assert_eq!(later.since(earlier), passed / 64);
    }
}
