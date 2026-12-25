// SPDX-License-Identifier: GPL-3.0-only

//! The cipher of KeeLoq, and the ways in which a remote gets a key of its own from the one of its maker. More than one
//! protocol uses them. They follow Momentum's `keeloq_common.c`, which has them from Microchip's papers and from
//! remotes that people took apart.

use crate::{Learning, Name};

/// One bit of the output for each value of five bits of the state.
const NONLINEAR: u32 = 0x3A5C_742E;

const fn bit(number: u32, at: u32) -> u32 {
    number >> at & 1
}

const fn mix(state: u32, taps: [u32; 5]) -> u32 {
    let [a, b, c, d, e] = taps;
    bit(NONLINEAR, bit(state, a) | bit(state, b) << 1 | bit(state, c) << 2 | bit(state, d) << 3 | bit(state, e) << 4)
}

const fn key_bit(key: u64, round: u32) -> u32 {
    (key >> (round % 64)) as u32 & 1
}

pub(crate) fn encrypt(plain: u32, key: u64) -> u32 {
    (0..528).fold(plain, |state, round| {
        let new = bit(state, 0) ^ bit(state, 16) ^ key_bit(key, round) ^ mix(state, [1, 9, 20, 26, 31]);
        state >> 1 | new << 31
    })
}

pub(crate) fn decrypt(hop: u32, key: u64) -> u32 {
    (0..528).fold(hop, |state, round| {
        let new = bit(state, 31) ^ bit(state, 15) ^ key_bit(key, 527 - round) ^ mix(state, [0, 8, 19, 25, 30]);
        state << 1 | new
    })
}

/// The key of one remote. None for the ways that are a question of their own.
///
/// `fixed` is the part of the code that stays the same: 4 bits of the button and 28 of the serial.
pub(crate) fn key_of_remote(learning: Learning, maker: u64, fixed: u32, seed: u32) -> Option<u64> {
    let serial = fixed & 0x0FFF_FFFF;
    let join = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    match learning {
        Learning::Simple => Some(maker),
        Learning::Normal => Some(join(decrypt(serial | 0x6000_0000, maker), decrypt(serial | 0x2000_0000, maker))),
        Learning::Secure => Some(join(decrypt(serial, maker), decrypt(seed, maker))),
        Learning::MagicXor => Some(join(serial, serial) ^ maker),
        Learning::MagicSerial1 => {
            let sum = (fixed as u8).wrapping_add((fixed >> 8) as u8);
            Some(join(fixed << 8 | u32::from(sum), maker as u32))
        }
        Learning::MagicSerial2 => Some(join(fixed.swap_bytes(), maker as u32)),
        Learning::MagicSerial3 => Some(maker & !0xFF_FFFF | u64::from(fixed & 0xFF_FFFF)),
        Learning::Faac => Some(join(encrypt(seed, maker), encrypt(seed & 0xFFFF_0000 | 0x544D, maker))),
        Learning::Unknown => None,
    }
}

/// What a remote of this maker writes beside its button and its counter in the part that it encrypts. A receiver uses
/// it to see that the code was read with the right key.
pub(crate) fn discriminator(maker: &Name, serial: u32) -> u32 {
    match maker.as_str() {
        "Aprimatic" => {
            // Two bits of parity in front of ten of the serial. Upstream found this in the recordings of three remotes.
            let ten = serial & 0x3FF;
            if ten.count_ones().is_multiple_of(2) { ten | 0xC00 } else { ten }
        }
        "DTM_Neo" | "FAAC_RC,XT" | "Mutanco_Mutancode" | "Came_Space" | "Genius_Bravo" | "GSN" | "Rosh" | "Rossi"
        | "Pecinin" | "Steelmate" => serial & 0xFFF,
        "NICE_Smilo" | "NICE_MHOUSE" | "JCM_Tech" => serial & 0xFF,
        "Beninca" | "Merlin" => 0,
        "Centurion" => 0x1CE,
        "Monarch" => 0x100,
        "Dea_Mio" => serial & 0xFF | (0xC + (serial >> 8 & 3)) << 8,
        _ => serial & 0x3FF,
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::format;

    use super::*;

    #[test]
    fn the_cipher_and_the_keys_are_those_of_upstream() {
        for case in oxiflipper_golden::open("subghz/keeloq").cases() {
            let mut words = case.name().split(' ').map(|word| u64::from_str_radix(word, 16).expect("it is hex"));
            let mut next = || words.next().expect("there are three");
            let (data, key, seed) = (next() as u32, next(), next() as u32);
            assert_eq!(format!("{:08X}", encrypt(data, key)), case.get("encrypted"));
            assert_eq!(format!("{:08X}", decrypt(data, key)), case.get("decrypted"));
            for (learning, field) in [
                (Learning::Normal, "normal"),
                (Learning::Secure, "secure"),
                (Learning::MagicXor, "magic_xor_1"),
                (Learning::Faac, "faac"),
                (Learning::MagicSerial1, "magic_serial_1"),
                (Learning::MagicSerial2, "magic_serial_2"),
                (Learning::MagicSerial3, "magic_serial_3"),
            ] {
                let ours = key_of_remote(learning, key, data, seed).expect("there is one");
                assert_eq!(format!("{ours:016X}"), case.get(field), "{field} of {}", case.name());
            }
        }
    }
}
