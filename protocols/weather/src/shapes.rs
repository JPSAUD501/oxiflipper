// SPDX-License-Identifier: GPL-3.0-only

//! The sensors that send a bit as a pair of pulses: how long theirs are, and what makes a message whole.
//!
//! Lengths, tolerances and checks are those of the app Weather Station, read from the file of each protocol. Where one
//! of them is more forgiving here, the text next to it says why.

use crate::check::{crc4, crc8, digest, digest_backwards, is_even, sum, sum_of_digits};
use crate::pairs::{Cells, End, Frame, Shape, Start, Window, Windows};
use crate::reading::{turned_bl999, twos_complement};
use crate::{Sensor, Temperature};

pub struct Listener {
    pub sensor: Sensor,
    /// How many of the first bits look like the preamble, and are zeros that are not heard.
    pub hidden: u8,
    /// How many bits come after the message and mean nothing.
    pub tail: u8,
    pub shape: Shape,
    /// The part of the bits that is kept, if the message came whole.
    pub check: fn(Frame) -> Option<u64>,
}

pub const COUNT: usize = 23;

const ANY: Window = Window::ANY;

/// Around the length of the high pulse, and of the low one.
const fn pair(high: u16, high_off: u16, low: u16, low_off: u16) -> Windows {
    [Window::near(high, high_off), Window::near(low, low_off)]
}

const fn low(low: u16, off: u16) -> Windows {
    [ANY, Window::near(low, off)]
}

const fn low_from(low: u16) -> Windows {
    [ANY, Window::from(low)]
}

const fn listener(sensor: Sensor, shape: Shape, check: fn(Frame) -> Option<u64>) -> Listener {
    Listener { sensor, hidden: 0, tail: 0, shape, check }
}

/// The most common one: a long pause before and after the bits.
const fn between_pauses(preamble: Windows, zero: Windows, one: Windows, end: &'static [Windows]) -> Shape {
    Shape { preamble, times: [1, u8::MAX], start: Start::Bits, cells: Cells::Each { zero, one }, end: End::After(end) }
}

/// How Acurite's sensors with a repeater send.
const ACURITE: Shape = Shape {
    preamble: pair(600, 180, 600, 180),
    // The first of four can be lost.
    times: [3, 4],
    start: Start::Bits,
    cells: Cells::Each { zero: pair(200, 90, 400, 90), one: pair(400, 90, 200, 90) },
    end: End::After(&[low_from(1000)]),
};

pub static LISTENERS: [Listener; COUNT] = [
    listener(
        Sensor::Infactory,
        Shape {
            preamble: pair(1000, 300, 1000, 300),
            times: [4, u8::MAX],
            start: Start::Mark(pair(500, 150, 8000, 1200)),
            cells: Cells::Each { zero: pair(500, 150, 2000, 300), one: pair(500, 150, 4000, 600) },
            end: End::After(&[low_from(15_000)]),
        },
        infactory,
    ),
    listener(
        Sensor::ThermoProTx4,
        between_pauses(low(9000, 1500), pair(500, 150, 2000, 300), pair(500, 150, 4000, 600), &[low(9000, 1500)]),
        thermopro,
    ),
    listener(
        Sensor::NexusTh,
        between_pauses(low(4000, 600), pair(500, 150, 1000, 300), pair(500, 150, 2000, 600), &[low(4000, 600)]),
        nexus,
    ),
    listener(
        Sensor::GtWt02,
        between_pauses(low(9000, 1200), pair(500, 150, 2000, 300), pair(500, 150, 4000, 600), &[low(9000, 1200)]),
        gt_wt02,
    ),
    listener(
        Sensor::GtWt03,
        Shape {
            preamble: pair(855, 240, 855, 240),
            times: [4, 4],
            start: Start::Bits,
            cells: Cells::Each { zero: pair(285, 120, 570, 120), one: pair(570, 120, 285, 120) },
            end: End::After(&[pair(855, 240, 855, 240)]),
        },
        gt_wt03,
    ),
    listener(
        Sensor::Acurite606Tx,
        between_pauses(
            low(8500, 1200),
            pair(500, 150, 2000, 300),
            pair(500, 150, 4000, 600),
            &[low(500, 150), low_from(6001)],
        ),
        acurite_606tx,
    ),
    listener(
        Sensor::Acurite609Txc,
        between_pauses(
            low(8500, 1200),
            pair(500, 150, 1000, 300),
            pair(500, 150, 2000, 600),
            &[low(500, 150), low_from(3001)],
        ),
        acurite_609txc,
    ),
    listener(
        Sensor::Acurite986,
        Shape {
            preamble: pair(1750, 750, 1750, 750),
            // The first of four can start in the noise.
            times: [3, u8::MAX],
            start: Start::Bits,
            cells: Cells::Each { zero: [ANY, Window::between(301, 799)], one: [ANY, Window::between(800, 1299)] },
            end: End::After(&[[ANY, Window::between(0, 300)], low_from(1300)]),
        },
        acurite_986,
    ),
    Listener {
        sensor: Sensor::LacrosseTx,
        hidden: 4,
        tail: 0,
        shape: Shape {
            preamble: pair(1300, 120, 1000, 240),
            times: [3, u8::MAX],
            start: Start::Bits,
            cells: Cells::Each { zero: pair(1300, 120, 1000, 240), one: pair(550, 120, 1000, 240) },
            end: End::Into(Window::from(3001)),
        },
        check: lacrosse,
    },
    listener(
        Sensor::Tx141ThBv2,
        Shape {
            preamble: pair(832, 240, 832, 240),
            times: [4, 4],
            start: Start::Bits,
            cells: Cells::Longer(Window::near(625, 240)),
            end: End::After(&[pair(624, 240, 832, 240)]),
        },
        tx141,
    ),
    listener(Sensor::Acurite592Txr, ACURITE, acurite_592txr),
    listener(
        Sensor::SolightTe44,
        between_pauses(low_from(3000), pair(490, 150, 980, 150), pair(490, 150, 1960, 150), &[low(490, 150)]),
        solight,
    ),
    listener(
        Sensor::AuriolHg06061,
        between_pauses(low(4000, 150), pair(500, 150, 1000, 150), pair(500, 150, 2000, 300), &[low(4000, 150)]),
        auriol_hg06061,
    ),
    listener(
        Sensor::Tx8300,
        Shape {
            preamble: [Window::NONE; 2],
            times: [0, 0],
            // Upstream takes the first bit for a zero always, so it hears nothing from 80 % of humidity on.
            start: Start::Bit { zero: pair(3880, 250, 3880, 250), one: pair(3880, 250, 5820, 250) },
            cells: Cells::Each { zero: pair(1940, 250, 1940, 250), one: pair(1940, 250, 3880, 500) },
            end: End::After(&[low_from(9700)]),
        },
        tx8300,
    ),
    listener(
        Sensor::WendoxW6726,
        Shape {
            preamble: pair(1955, 300, 5865, 600),
            times: [5, 11],
            start: Start::Bits,
            cells: Cells::Each { zero: pair(1955, 300, 5865, 900), one: pair(5865, 600, 1955, 300) },
            end: End::Into(Window::from(7821)),
        },
        wendox,
    ),
    listener(
        Sensor::AuriolAhfl,
        between_pauses(low(9000, 150), pair(500, 150, 2000, 300), pair(500, 150, 4000, 600), &[low(9000, 1200)]),
        auriol_ahfl,
    ),
    listener(
        Sensor::KedsumTh,
        between_pauses(
            pair(500, 150, 8000, 600),
            pair(500, 150, 2000, 300),
            pair(500, 150, 4000, 600),
            &[low(8000, 600)],
        ),
        kedsum,
    ),
    listener(
        Sensor::EmosE601x,
        Shape {
            preamble: pair(1820, 200, 260, 100),
            times: [1, u8::MAX],
            start: Start::Bits,
            cells: Cells::Each { zero: pair(260, 100, 800, 100), one: pair(800, 100, 260, 100) },
            end: End::At(120),
        },
        emos,
    ),
    listener(Sensor::Acurite5n1, ACURITE, acurite_5n1),
    listener(
        Sensor::Bresser3ch,
        Shape {
            preamble: pair(750, 150, 750, 150),
            times: [4, 4],
            start: Start::Bits,
            cells: Cells::Each { zero: pair(250, 150, 500, 150), one: pair(500, 150, 250, 150) },
            end: End::At(40),
        },
        bresser,
    ),
    // The same sensor sends this one first. The app does not know it, but upstream's firmware does.
    Listener {
        sensor: Sensor::Bresser3ch,
        hidden: 0,
        tail: 16,
        shape: between_pauses(low_from(3900), pair(475, 150, 950, 150), pair(475, 150, 1900, 150), &[low_from(3900)]),
        check: bresser_older,
    },
    listener(
        Sensor::VaunoEn8822c,
        between_pauses(low(7760, 150), pair(500, 150, 1940, 150), pair(500, 150, 3880, 150), &[low(7760, 150)]),
        vauno,
    ),
    listener(
        Sensor::Bl999,
        Shape {
            preamble: low(9000, 1300),
            times: [1, u8::MAX],
            start: Start::Bits,
            cells: Cells::Each { zero: pair(550, 500, 1850, 600), one: pair(550, 500, 3900, 700) },
            // Upstream does not wait for the end, and so takes one in sixteen messages of a GT-WT02 for one of these.
            end: End::After(&[low_from(7701)]),
        },
        bl999,
    ),
];

/// All of the message, which fits 64 bits.
fn whole(frame: Frame, is_right: impl FnOnce(u64) -> bool) -> Option<u64> {
    let data = frame.bits as u64;
    is_right(data).then_some(data)
}

/// The byte that starts at each of these bits.
fn bytes<const N: usize>(data: u64, places: [u32; N]) -> [u8; N] {
    places.map(|place| (data >> place) as u8)
}

fn infactory(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        // The channel stands where the sum is, and the sum where the channel is.
        let [first, second, third, last] = bytes(data, [32, 24, 16, 8]);
        let second = second & 0x0F | (data as u8 & 0x0F) << 4;
        let sum = crc4(&[first, second, third, last], 0x3, 0) ^ (data >> 4 & 0xF) as u8;
        u64::from(sum) == data >> 28 & 0xF
    })
}

fn thermopro(frame: Frame) -> Option<u64> {
    // The kind of sensor. There is no sum.
    whole(frame, |data| matches!(data >> 33, 6 | 9))
}

/// There is no sum, so this asks for values that make sense, as upstream's firmware does.
fn nexus(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let range = Temperature::from_celsius(-500)..=Temperature::from_celsius(1000);
        let makes_sense = data & 0xFF <= 100 && range.contains(&twos_complement(data >> 12));
        // A Rubicson looks the same, and has a sum in place of the humidity.
        data >> 8 & 0xF == 0xF && makes_sense && !has_rubicson_sum(data)
    })
}

/// Solight and Rubicson sell the same sensor.
fn has_rubicson_sum(data: u64) -> bool {
    let [first, second, third, last] = bytes(data, [28, 20, 12, 0]);
    crc8(&[first, second, third, 0xF0, last], 0x31, 0x6C) == 0
}

fn gt_wt02(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let sum = sum_of_digits(data >> 9, 7) + (data >> 5 & 0xE) as u32;
        u64::from(sum & 0x3F) == data & 0x3F
    })
}

fn gt_wt03(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let mut sum = 0;
        for byte in bytes(data, [33, 25, 17, 9]) {
            for bit in (0..8).rev().filter(|bit| byte >> bit & 1 != 0) {
                sum ^= (0x3100_u16 >> (7 - bit)) as u8;
            }
        }
        sum ^ (data >> 1) as u8 == 0x2D
    })
}

fn acurite_606tx(frame: Frame) -> Option<u64> {
    whole(frame, |data| digest(&bytes(data, [24, 16, 8]), 0x98, 0xF1) == data as u8)
}

fn acurite_609txc(frame: Frame) -> Option<u64> {
    whole(frame, |data| sum(&bytes(data, [32, 24, 16, 8])) == data as u8)
}

fn acurite_986(frame: Frame) -> Option<u64> {
    whole(frame, |data| crc8(&bytes(data, [32, 24, 16, 8]), 0x07, 0) == data as u8)
}

fn lacrosse(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let is_known = matches!(data >> 32 & 0xF, 0x0 | 0xE);
        // Two digits come again, and upstream does not look at that. A bit that makes the others even is there too, but
        // rtl_433 is not sure what it covers in all of them.
        let is_repeated = data >> 16 & 0xFF == data >> 4 & 0xFF;
        data >> 36 & 0xF == 0xA && is_known && is_repeated && u64::from(sum_of_digits(data >> 4, 9) & 0xF) == data & 0xF
    })
}

fn tx141(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let data = if frame.count == 41 { data >> 1 } else { data };
        digest_backwards(&bytes(data, [32, 24, 16, 8]), 0x31, 0xF4) == data as u8
    })
}

fn acurite_592txr(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let bytes = bytes(data, [48, 40, 32, 24, 16, 8]);
        sum(&bytes) == data as u8 && is_even(&bytes[2..])
    })
}

fn acurite_5n1(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let bytes = bytes(data, [56, 48, 40, 32, 24, 16, 8]);
        // The other kind of message has the direction of the wind and the rain, and upstream does not know it either.
        sum(&bytes) == data as u8 && is_even(&bytes[2..]) && bytes[2] & 0x3F == 0x38
    })
}

fn solight(frame: Frame) -> Option<u64> {
    whole(frame, |data| data >> 8 & 0xF == 0xF && has_rubicson_sum(data))
}

fn auriol_hg06061(frame: Frame) -> Option<u64> {
    whole(frame, |data| data >> 8 & 0xF == 0xE && data >> 4 != 0xFFFF_FFFF)
}

/// The message comes twice, the second time with every bit turned around.
fn tx8300(frame: Frame) -> Option<u64> {
    let [first, second] = [frame.bits >> 40, frame.bits >> 8].map(|half| half as u32);
    let digits = sum_of_digits(first.into(), 8);
    let of_two_bits = sum_of_digits((first & 0x5555_5555).into(), 8);
    let sum = (!digits & 0xF) << 4 | !of_two_bits & 0xF;
    (first == !second && second != 0 && sum as u8 == frame.bits as u8).then_some(first.into())
}

fn wendox(frame: Frame) -> Option<u64> {
    whole(frame, |data| u64::from(crc4(&bytes(data, [28, 20, 12, 4]), 0x9, 0xD)) == data & 0xF)
}

fn auriol_ahfl(frame: Frame) -> Option<u64> {
    // Upstream forgets that the sum has only six bits, and so loses the messages whose digits come to 64 or more.
    whole(frame, |data| data >> 6 & 0xF == 0x4 && u64::from(sum_of_digits(data >> 6, 9) & 0x3F) == data & 0x3F)
}

fn kedsum(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let sum = crc4(&bytes(data, [32, 24, 16, 8]), 0x3, 0);
        u64::from(sum) ^ (data >> 4 & 0xF) == data & 0xF
    })
}

fn emos(frame: Frame) -> Option<u64> {
    let bits = frame.bits;
    let sum = (2..15).fold(0_u8, |sum, byte| sum.wrapping_add((bits >> (8 * byte)) as u8));
    (bits >> 96 == 0xAA_A583 && sum == (bits >> 8) as u8).then_some((bits >> 16) as u64 & 0xFFFF_FFFF_FFFF)
}

fn bresser(frame: Frame) -> Option<u64> {
    whole(frame, |data| sum(&bytes(data, [32, 24, 16, 8])) == data as u8)
}

/// There is no sum, so this asks for values that make sense.
fn bresser_older(frame: Frame) -> Option<u64> {
    let data = (frame.bits >> 16) as u64;
    let [id, flags, humidity] = [data >> 28 & 0xFF, data >> 24 & 0xF, data & 0xFF];
    let makes_sense = !matches!(id, 0 | 0xFF)
        && !matches!(flags, 0 | 0xF)
        && data >> 12 & 0xFFF != 0xFFF
        && data >> 8 & 0xF == 0xF
        && (20..=95).contains(&humidity);
    (makes_sense && frame.bits & 0xFFFF == 0).then_some(data)
}

fn vauno(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let sum = sum_of_digits(data >> 6, 9);
        sum != 0 && u64::from(sum & 0x3F) == data & 0x3F
    })
}

fn bl999(frame: Frame) -> Option<u64> {
    whole(frame, |data| {
        let turned = turned_bl999(data);
        // What it can measure. A sum of one digit is little to go by.
        let range = Temperature::from_celsius(-400)..=Temperature::from_celsius(500);
        u64::from(sum_of_digits(turned, 8) & 0xF) == turned >> 32 && range.contains(&twos_complement(turned >> 12))
    })
}
