// SPDX-License-Identifier: GPL-3.0-only

//! Triple DES with two keys, which is all that a Lite does with secrets. The tables are the ones of FIPS 46-3.

/// The two halves of a key, each made into what its 16 rounds need.
#[derive(Clone, Debug)]
pub struct Keys([[u64; 16]; 2]);

impl Keys {
    pub fn new(key: &[u8; 16]) -> Self {
        let (halves, _) = key.as_chunks();
        Self([schedule(u64::from_be_bytes(halves[0])), schedule(u64::from_be_bytes(halves[1]))])
    }

    /// Encrypts one block. The halves of the key can change places.
    pub fn encrypt(&self, block: [u8; 8], is_swapped: bool) -> [u8; 8] {
        let Self([first, second]) = self;
        let (first, second) = if is_swapped { (second, first) } else { (first, second) };
        // The permutations between two of the three passes undo each other.
        let mut block = permute(u64::from_be_bytes(block), 64, &START);
        block = rounds(block, first.iter());
        block = rounds(block, second.iter().rev());
        block = rounds(block, first.iter());
        permute(block, 64, &END).to_be_bytes()
    }
}

/// Takes the bits at these places, counted from 1 at the highest one.
fn permute(bits: u64, width: u32, places: &[u8]) -> u64 {
    places.iter().fold(0, |all, place| all << 1 | bits >> (width - u32::from(*place)) & 1)
}

/// What each round takes out of a key: 8 times 6 bits, each in a byte of its own.
fn schedule(key: u64) -> [u64; 16] {
    const HALF: u64 = (1 << 28) - 1;
    let chosen = permute(key, 64, &CHOICE_1);
    let (mut left, mut right) = (chosen >> 28, chosen & HALF);
    core::array::from_fn(|round| {
        let by = if matches!(round, 0 | 1 | 8 | 15) { 1 } else { 2 };
        let turn = |half: u64| (half << by | half >> (28 - by)) & HALF;
        (left, right) = (turn(left), turn(right));
        let bits = permute(left << 28 | right, 56, &CHOICE_2);
        (0..8).fold(0, |all, at| all | (bits >> (6 * at) & 0x3F) << (8 * at))
    })
}

fn rounds<'a>(block: u64, keys: impl Iterator<Item = &'a u64>) -> u64 {
    let (mut left, mut right) = ((block >> 32) as u32, block as u32);
    for key in keys {
        // Each box gets four bits and their neighbors on both sides, from the last box to the first.
        let mut around = right.rotate_left(1);
        let mut mixed = 0;
        for ((of_box, places), key) in BOXES.iter().zip(&PLACES).rev().zip(key.to_le_bytes()) {
            let six = around as u8 & 0x3F ^ key;
            let four = u32::from(of_box[usize::from(six >> 1)] >> ((six & 1) * 4));
            let [a, b, c, d] = *places;
            mixed |= (four >> 3 & 1) << a | (four >> 2 & 1) << b | (four >> 1 & 1) << c | (four & 1) << d;
            around = around.rotate_right(4);
        }
        (left, right) = (right, left ^ mixed);
    }
    u64::from(right) << 32 | u64::from(left)
}

const START: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2, 60, 52, 44, 36, 28, 20, 12, 4, 62, 54, 46, 38, 30, 22, 14, 6, 64, 56, 48, 40, 32,
    24, 16, 8, 57, 49, 41, 33, 25, 17, 9, 1, 59, 51, 43, 35, 27, 19, 11, 3, 61, 53, 45, 37, 29, 21, 13, 5, 63, 55, 47,
    39, 31, 23, 15, 7,
];
const END: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32, 39, 7, 47, 15, 55, 23, 63, 31, 38, 6, 46, 14, 54, 22, 62, 30, 37, 5, 45, 13, 53, 21,
    61, 29, 36, 4, 44, 12, 52, 20, 60, 28, 35, 3, 43, 11, 51, 19, 59, 27, 34, 2, 42, 10, 50, 18, 58, 26, 33, 1, 41, 9,
    49, 17, 57, 25,
];
const CHOICE_1: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18, 10, 2, 59, 51, 43, 35, 27, 19, 11, 3, 60, 52, 44, 36, 63, 55,
    47, 39, 31, 23, 15, 7, 62, 54, 46, 38, 30, 22, 14, 6, 61, 53, 45, 37, 29, 21, 13, 5, 28, 20, 12, 4,
];
const CHOICE_2: [u8; 48] = [
    14, 17, 11, 24, 1, 5, 3, 28, 15, 6, 21, 10, 23, 19, 12, 4, 26, 8, 16, 7, 27, 20, 13, 2, 41, 52, 31, 37, 47, 55, 30,
    40, 51, 45, 33, 48, 44, 49, 39, 56, 34, 53, 46, 42, 50, 36, 29, 32,
];

/// Where the four bits of each box go, from the highest one on, as shifts. It is the permutation P the other way around.
const PLACES: [[u8; 4]; 8] = places();

const fn places() -> [[u8; 4]; 8] {
    const P: [u8; 32] = [
        16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10, 2, 8, 24, 14, 32, 27, 3, 9, 19, 13, 30, 6, 22, 11,
        4, 25,
    ];
    let mut places = [[0; 4]; 8];
    let mut at = 0;
    while at < 32 {
        let from = P[at] as usize - 1;
        places[from / 4][from % 4] = 31 - at as u8;
        at += 1;
    }
    places
}

/// The boxes, with the answers for an even number in the lower half of a byte and those for the odd one after it in the
/// upper half.
const BOXES: [[u8; 32]; 8] = boxes();

const fn boxes() -> [[u8; 32]; 8] {
    /// Four rows of 16 for each box, as the standard has them.
    const ROWS: [[u64; 4]; 8] = [
        [0xE4D12FB83A6C5907, 0x0F74E2D1A6CB9538, 0x41E8D62BFC973A50, 0xFC8249175B3EA06D],
        [0xF18E6B34972DC05A, 0x3D47F28EC01A69B5, 0x0E7BA4D158C6932F, 0xD8A13F42B67C05E9],
        [0xA09E63F51DC7B428, 0xD709346A285ECBF1, 0xD6498F30B12C5AE7, 0x1AD069874FE3B52C],
        [0x7DE3069A1285BC4F, 0xD8B56F03472C1AE9, 0xA690CB7DF13E5284, 0x3F06A1D8945BC72E],
        [0x2C417AB6853FD0E9, 0xEB2C47D150FA3986, 0x421BAD78F9C5630E, 0xB8C71E2D6F09A453],
        [0xC1AF92680D34E75B, 0xAF427C9561DE0B38, 0x9EF528C3704A1DB6, 0x432C95FABE17608D],
        [0x4B2EF08D3C975A61, 0xD0B7491AE35C2F86, 0x14BDC37EAF680592, 0x6BD814A7950FE23C],
        [0xD2846FB1A93E50C7, 0x1FD8A374C56B0E92, 0x7B419CE206ADF358, 0x21E74A8DFC90356B],
    ];
    let mut boxes = [[0; 32]; 8];
    let mut at = 0;
    while at < 8 * 64 {
        let (of_box, six) = (at / 64, at % 64);
        // The first and the last bit are the row.
        let (row, column) = (six >> 4 & 2 | six & 1, six >> 1 & 0x0F);
        let four = (ROWS[of_box][row] >> (60 - 4 * column) & 0x0F) as u8;
        boxes[of_box][six >> 1] |= four << ((six & 1) * 4);
        at += 1;
    }
    boxes
}
