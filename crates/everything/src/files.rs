// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::Display;
use core::str::FromStr;

use oxiflipper_files::{
    Decimal, Error, Header, Line, List, Part, Reader, Saved, Update, Value, Writer, header, parts, saved_header,
};

pub fn call() {
    keep![Reader::<256>::default, Reader::<256>::next, Reader::<256>::finish, Reader::<256>::at, whole];
    keep![Header::<u8>::new, Header::<u8>::read, Header::<u8>::missing, header];
    keep![Saved::read, saved_header];
    keep![
        Value::text,
        Value::raw,
        Value::beginning,
        Value::words,
        Value::numbers::<u32>,
        Value::numbers::<i32>,
        Value::decimals,
        Value::bytes,
        Value::hex,
        Value::switches,
        List::<u32>::one,
        List::<u8>::all::<4>,
    ];
    keep![Update::<2>::new, Update::<2>::scan, pieces, write, Decimal::from_str, <Decimal as Display>::fmt];
}

fn whole(text: &[u8], each: &mut dyn FnMut(Part<'_>) -> Result<(), Error>) -> Result<(), Error> {
    parts(text, each)
}

fn pieces(update: &Update<'_, 2>) {
    crate::iterator(update.pieces());
}

fn write(lines: &[Line<'_>], out: &mut [u8]) -> usize {
    Writer::new(lines.iter().copied()).fill(out)
}
