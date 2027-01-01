// SPDX-License-Identifier: GPL-3.0-only

//! The kinds of number that no message of ours has, and that a message of someone else may have.

use oxiflipper_protocol::{Broken, Write, Writer, fields};

/// What `protoc --encode` 3.21.12 wrote for
///
/// ```proto
/// message Numbers {
///   fixed32 a = 1; fixed64 b = 2; float c = 3; double d = 4;
///   sint32 e = 5; sint64 f = 6; sint64 g = 7; sint64 h = 16; fixed32 zero = 17;
/// }
/// ```
///
/// with `a: 3735928559 b: 81985529216486895 c: 433.92 d: -0.1 e: -1 f: 64 g: 9223372036854775807 h: -9223372036854775808
/// zero: 0`.
const WRITTEN: &[u8] = &[
    0x0d, 0xef, 0xbe, 0xad, 0xde, 0x11, 0xef, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23, 0x01, 0x1d, 0xc3, 0xf5, 0xd8, 0x43,
    0x21, 0x9a, 0x99, 0x99, 0x99, 0x99, 0x99, 0xb9, 0xbf, 0x28, 0x01, 0x30, 0x80, 0x01, 0x38, 0xfe, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0x01, 0x80, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
];

#[derive(Debug, Default, PartialEq)]
struct Numbers {
    a: u32,
    b: u64,
    c: f32,
    d: f64,
    e: i64,
    f: i64,
    g: i64,
    h: i64,
    zero: u32,
}

const NUMBERS: Numbers = Numbers {
    a: 0xDEAD_BEEF,
    b: 0x0123_4567_89AB_CDEF,
    c: 433.92,
    d: -0.1,
    e: -1,
    f: 64,
    g: i64::MAX,
    h: i64::MIN,
    zero: 0,
};

fn read(bytes: &[u8]) -> Result<Numbers, Broken> {
    let mut numbers = Numbers::default();
    for field in fields(bytes) {
        match field? {
            (1, value) => numbers.a = value.fixed32()?,
            (2, value) => numbers.b = value.fixed64()?,
            (3, value) => numbers.c = f32::from_bits(value.fixed32()?),
            (4, value) => numbers.d = f64::from_bits(value.fixed64()?),
            (5, value) => numbers.e = value.signed()?,
            (6, value) => numbers.f = value.signed()?,
            (7, value) => numbers.g = value.signed()?,
            (16, value) => numbers.h = value.signed()?,
            (17, value) => numbers.zero = value.fixed32()?,
            _ => {}
        }
    }
    Ok(numbers)
}

impl Write for Numbers {
    fn write(&self, to: &mut Writer<'_>) {
        to.fixed32(1, self.a);
        to.fixed64(2, self.b);
        to.fixed32(3, self.c.to_bits());
        to.fixed64(4, self.d.to_bits());
        to.signed(5, self.e);
        to.signed(6, self.f);
        to.signed(7, self.g);
        to.signed(16, self.h);
        to.fixed32(17, self.zero);
    }
}

#[test]
fn numbers_are_those_of_protoc() {
    assert_eq!(read(WRITTEN), Ok(NUMBERS));

    let mut buffer = [0; 64];
    let mut writer = Writer::new(&mut buffer);
    NUMBERS.write(&mut writer);
    let length = writer.finish().expect("it fits");
    assert_eq!(&buffer[..length], WRITTEN);
}

#[test]
fn a_number_that_is_cut_is_no_number() {
    assert_eq!(read(&WRITTEN[..4]), Err(Broken::Wire));
    assert_eq!(read(&WRITTEN[..13]), Err(Broken::Wire));
}
