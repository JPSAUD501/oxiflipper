// SPDX-License-Identifier: GPL-3.0-only

//! A sound for the pictures of the screens. The files of a scene are text, so each sample here is also a letter: two
//! channels of 8 bits, where two small bytes make the low half of the wave and a letter of two bytes the high half.

const RATE: u32 = 1024;
const SECONDS: u32 = 8;
const HEAD: usize = 44;
const LENGTH: usize = HEAD + (RATE * SECONDS * 2) as usize;

static BYTES: [u8; LENGTH] = bells();

/// Eight seconds of a bell that rings every second.
pub const BELLS: &str = match str::from_utf8(&BYTES) {
    Ok(text) => text,
    Err(_) => panic!("a sample is not a letter"),
};

const fn put(bytes: &mut [u8; LENGTH], at: usize, value: u32) {
    let value = value.to_le_bytes();
    let mut place = 0;
    while place < 4 {
        bytes[at + place] = value[place];
        place += 1;
    }
}

const fn bells() -> [u8; LENGTH] {
    let head = *b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\0\0\0\0\0\0\0\0\x02\0\x08\0data\0\0\0\0";
    let mut bytes = [0; LENGTH];
    let mut at = 0;
    while at < HEAD {
        bytes[at] = head[at];
        at += 1;
    }
    put(&mut bytes, 24, RATE);
    put(&mut bytes, 28, RATE * 2);
    put(&mut bytes, 40, RATE * SECONDS * 2);
    let mut sample = 0;
    while sample < RATE * SECONDS {
        // Two triangles, a little apart, that fade from the first sample of each second on.
        let one = triangle(sample * 9);
        let two = triangle(sample * 14);
        let left = (RATE - sample % RATE) as i32;
        let height = (one * 2 + two) * left / (RATE as i32) / 256;
        let place = HEAD + sample as usize * 2;
        if height < 0 {
            let low = (128 + height) as u8;
            bytes[place] = if low > 127 { 127 } else { low };
            bytes[place + 1] = bytes[place];
        } else {
            // The mean of the first byte of a letter and of its second one is never under 161.
            let both = 322 + height as u32 * 3 / 4;
            let first = if both > 0xDF + 0xBF { 0xDF } else { both - 0xBF + 1 };
            let first = if first < 0xC2 { 0xC2 } else { first };
            let second = both - first;
            bytes[place] = first as u8;
            bytes[place + 1] = if second < 0x80 {
                0x80
            } else if second > 0xBF {
                0xBF
            } else {
                second as u8
            };
        }
        sample += 1;
    }
    bytes
}

/// Between -8192 and 8192, once in 1024.
const fn triangle(phase: u32) -> i32 {
    let at = (phase % 1024) as i32;
    if at < 512 { at * 32 - 8192 } else { 24_576 - at * 32 }
}
