// SPDX-License-Identifier: GPL-3.0-only

/// How many codes a list has.
pub const COUNT: usize = 38;
/// Ten digits, and the end of the line as Momentum's app writes it.
const LINE: usize = 12;
pub const SIZE: usize = COUNT * LINE;

const FOUR_BYTES: [u64; 4] = [0x1234_5678, 0x0123_4567, 0x9876_5432, 0xFEDC_BA98];
const THREE_BYTES: [u64; 4] = [0x12_3456, 0x01_2345, 0x98_7654, 0xFE_DCBA];

/// The codes that a building may have given out beside this one: with its first byte, which is that of the maker or of
/// the customer, and then with its first two.
pub fn codes([first, second]: [u8; 2]) -> impl Iterator<Item = u64> {
    let (first, second) = (u64::from(first), u64::from(second));
    let of_one_digit = |ones: u64| (1..=0xF).map(move |digit| digit * ones);
    let one = of_one_digit(0x1111_1111).chain(FOUR_BYTES).map(move |rest| first << 32 | rest);
    let two = of_one_digit(0x11_1111).chain(THREE_BYTES).map(move |rest| first << 32 | second << 24 | rest);
    one.chain(two)
}

/// The text of the whole list.
pub fn list(start: [u8; 2]) -> [u8; SIZE] {
    let mut text = [0; SIZE];
    for (line, code) in text.as_chunks_mut::<LINE>().0.iter_mut().zip(codes(start)) {
        line.copy_from_slice(b"0000000000\r\n");
        for (at, digit) in line[..10].iter_mut().rev().enumerate() {
            *digit = b"0123456789ABCDEF"[(code >> (4 * at) & 0xF) as usize];
        }
    }
    text
}
