// SPDX-License-Identifier: GPL-3.0-only

//! Numbers of few bytes, and bits without some of them, as Momentum has them.

use oxiflipper_golden::open;
use oxiflipper_signal::{
    varint::{self, TooLarge},
    without_every,
};

fn read(bytes: &[u8]) -> Result<Option<u32>, TooLarge> {
    let mut reader = varint::Reader::new();
    let mut number = None;
    for byte in bytes {
        number = reader.feed(*byte)?;
    }
    assert_eq!(reader.is_inside(), number.is_none());
    Ok(number)
}

#[test]
fn numbers_have_the_bytes_of_momentum() {
    for case in open("toolbox/varints").cases() {
        let number: i64 = case.name().parse().expect("a number");
        if case.find("plain").is_some() {
            let (number, bytes) = (number as u32, case.hex("plain"));
            assert_eq!(varint::bytes(number).collect::<Vec<_>>(), bytes, "{number}");
            assert_eq!(read(&bytes), Ok(Some(number)));
        }
        if case.find("signed").is_some() {
            let (number, bytes) = (number as i32, case.hex("signed"));
            assert_eq!(varint::bytes(varint::from_signed(number)).collect::<Vec<_>>(), bytes, "{number}");
            assert_eq!(read(&bytes).map(|read| read.map(varint::to_signed)), Ok(Some(number)));
        }
    }
    // Momentum loses the highest bit of these two.
    for number in [i32::MIN, i32::MAX] {
        assert_eq!(varint::to_signed(varint::from_signed(number)), number);
    }
}

#[test]
fn a_number_that_is_too_large_or_cut_is_none() {
    assert_eq!(read(&[0xFF, 0xFF, 0xFF, 0xFF, 0x10]), Err(TooLarge));
    assert_eq!(read(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x01]), Err(TooLarge));
    assert_eq!(read(&[0x80, 0x80]), Ok(None));
    // More zeros than there is any need for are still a zero.
    assert_eq!(read(&[&[0x80; 300][..], &[0]].concat()), Ok(Some(0)));
}

#[test]
fn bits_are_left_out_as_in_momentum() {
    for case in open("toolbox/bits").cases() {
        let [length, every, count] = ["length", "every", "count"].map(|key| case.get(key).parse().expect("a number"));
        let left = case.hex("left");
        let mut to = vec![0; left.len()];
        assert_eq!(without_every(every, &case.hex("bits"), 0, length, &mut to), count, "{}", case.name());
        assert_eq!(to, left, "{}", case.name());
    }
}
