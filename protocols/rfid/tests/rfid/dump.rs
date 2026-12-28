// SPDX-License-Identifier: GPL-3.0-only

//! Blanks as their data sheets have them, that are asked what is written on them.

use oxiflipper_rfid::t5577::{Page, ask_for};
use oxiflipper_rfid::{Card, EmWords, Said, TBlocks, em4305};
use oxiflipper_signal::{Joined, Level, Manchester, Pulse};

use crate::card;

const EM4100: &str = "EM4100 5800856402";

fn bits(word: u32) -> impl DoubleEndedIterator<Item = bool> + Clone {
    (0..32).rev().map(move |at| word >> at & 1 == 1)
}

/// Each bit starts with a change of the level, and a zero, or a one where `is_split`, has another one inside.
fn biphase(bits: impl Iterator<Item = bool>, half: u32, is_split: bool) -> Vec<Pulse> {
    let mut level = Level::Low;
    let mut halves = Vec::new();
    for bit in bits {
        level = !level;
        halves.push(Pulse::new(level, half));
        if bit == is_split {
            level = !level;
        }
        halves.push(Pulse::new(level, half));
    }
    Joined::new(halves).collect()
}

fn manchester(bits: impl Iterator<Item = bool>, half: u32) -> Vec<Pulse> {
    Manchester::pulses(bits.map(|bit| if bit { Level::High } else { Level::Low }), half).collect()
}

/// What a person sees of a chip that says each block from its second half on, as after the noise of a question.
fn read_all(card: &Card, first: [u32; 8], second: [u32; 4], send: impl Fn(&[bool]) -> Vec<Pulse>) -> Vec<Option<Said>> {
    let mut blocks = TBlocks::new(card).expect("the chip can be asked");
    for (page, at) in TBlocks::questions() {
        assert!(ask_for(page, at).is_some());
        let content = if page == Page::First { first[usize::from(at)] } else { second[usize::from(at)] };
        let said: Vec<bool> = std::iter::repeat_n(bits(content), 4).flatten().skip(13 + usize::from(at)).collect();
        blocks.begin(page, at);
        send(&said).into_iter().any(|pulse| blocks.feed(page, at, pulse));
    }
    TBlocks::questions().map(|(page, at)| blocks.block(page, at)).collect()
}

/// Whether it is the block, as far as it is said to be.
fn is_turned(said: Option<Said>, block: u32) -> bool {
    matches!(said, Some(Said::Turned(bits)) if (0..32).any(|turn| bits.rotate_left(turn) == block))
}

#[test]
fn the_blocks_of_a_t5577_are_exact_where_something_says_so() {
    let card = card(EM4100);
    let image = card.t5577().expect("a reader hears it");
    let &[config, one, two] = image.blocks() else { panic!("it has two") };
    // Another writer began the same card at its eighth bit, and has a wish of its own about the start.
    let all = (u64::from(one) << 32 | u64::from(two)).rotate_left(7);
    let first = [config | 1, (all >> 32) as u32, all as u32, 0x5124_3648, 0, u32::MAX, 0xCAFE_BABE, 0];
    let second = [config, 0xE015_0A42, 0x1234_5678, 0];
    let send = |bits: &[bool]| manchester(bits.iter().copied(), 256);
    let read = read_all(&card, first, second, send);
    assert_eq!(read[..3], [first[0], first[1], first[2]].map(|block| Some(Said::Exact(block))));
    assert!(is_turned(read[3], first[3]) && is_turned(read[6], first[6]) && is_turned(read[9], second[2]));
    assert_eq!([read[4], read[5], read[7]], [Some(Said::Alike); 3]);
    assert_eq!(read[8], Some(Said::Exact(second[1])));

    // From its start the card has the same bit at both ends, so a beginning one bit away would sound the same.
    let first = [config, one, two, 0, 0, 0, 0, 0];
    let read = read_all(&card, first, second, send);
    assert_eq!(read[1..3], [one, two].map(|block| Some(Said::Likely(block))));
}

#[test]
fn a_line_that_changes_with_each_bit_tells_a_zero_from_a_one() {
    for (name, is_split) in [("Jablotron 0123456789", false), ("GProxII F812D7A12048120481204012", true)] {
        let card = card(name);
        let image = card.t5577().expect("a reader hears it");
        let mut first = [0; 8];
        first[..image.blocks().len()].copy_from_slice(image.blocks());
        first[7] = u32::MAX;
        let read = read_all(&card, first, [0; 4], |bits| biphase(bits.iter().copied(), 256, is_split));
        let is_said = |(said, block): (&Option<Said>, u32)| matches!(said, Some(Said::Exact(bits) | Said::Likely(bits)) if *bits == block);
        assert!(read.iter().zip(first).all(is_said), "{name}: {read:x?}");
    }
}

#[test]
fn an_em4305_says_its_words() {
    // Eight bits of yes, then each byte from its lowest bit with a parity, a parity for each column, and a zero.
    let answer = |word: u32| {
        let mut said: Vec<bool> = bits(0b0000_1010 << 24).take(8).collect();
        for byte in word.to_le_bytes() {
            said.extend((0..8).map(|at| byte >> at & 1 == 1));
            said.push(byte.count_ones() % 2 == 1);
        }
        let columns = word.to_le_bytes().into_iter().fold(0, |columns, byte| columns ^ byte);
        said.extend((0..8).map(|at| columns >> at & 1 == 1));
        said.push(false);
        said
    };
    let card = card(EM4100);
    let mut words = EmWords::new(&card).expect("the chip sends it");
    assert_eq!(em4305::ask_for(4).map(Vec::from_iter), Some(em4305::ask().collect()));
    for at in EmWords::questions() {
        let word = 0x8765_4321u32.rotate_left(at.into());
        words.begin();
        // It goes on with its card, which starts with ones.
        let said = answer(word).into_iter().chain([true; 9]);
        assert_eq!(manchester(said, 256).into_iter().find_map(|pulse| words.feed(pulse)), Some(word));
    }
}
