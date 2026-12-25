// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::file;

/// The number that Momentum's app gives to the timer of the speaker.
fn level(sum: i32) -> u16 {
    ((0x2_0000 + sum) >> 8) as u16
}

#[test]
fn a_song_of_momentum_sounds_the_same_and_is_saved_the_same() {
    const TICKS: usize = 20;
    for case in oxiflipper_golden::open("apps/flizzer_tracker").cases() {
        let name = case.name();
        let bytes: Vec<u8> = case.hex("file");
        let (song, saved) = file::read_and_save(&bytes);
        assert_eq!(saved, bytes, "{name}");

        let mut player = Player::default();
        player.play(&song);
        let (mut ticks, mut hash, mut first) = (0, 0x811c_9dc5u32, Vec::new());
        let samples: Vec<u16> = case
            .get("samples")
            .split_whitespace()
            .map(|sample| u16::from_str_radix(sample, 16).expect("it is hex"))
            .collect();
        for (piece, sound) in case.get("sound").split_whitespace().enumerate() {
            loop {
                if player.until_tick >= RATE {
                    if ticks == TICKS {
                        ticks = 0;
                        break;
                    }
                    ticks += 1;
                }
                let level = level(player.next(&song).expect("it goes on"));
                if first.len() < samples.len() && (level != 512 || !first.is_empty()) {
                    first.push(level);
                    assert!(samples.starts_with(&first), "{name}: {first:x?} is not {samples:x?}");
                }
                for byte in level.to_le_bytes() {
                    hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
                }
            }
            let heard = format!("{hash:08x}:{}:{}", player.position, player.row);
            assert_eq!(heard, sound, "{name}, ticks from {}", piece * TICKS);
            hash = 0x811c_9dc5;
        }
    }
}
