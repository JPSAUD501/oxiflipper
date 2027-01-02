// SPDX-License-Identifier: GPL-3.0-only

//! That the image is moved right is not tested here. `cargo modules` compares each module with what the linker makes.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use oxiflipper_hash::sha256;
use oxiflipper_modules::{Beside, Build, HEADER, Lengths, Listed, Manifest, Moves, Refusal, Source, header, read};

const BASE: u32 = 0x2001_E008;
const BUILD: Build = Build([7; 16]);
/// It lends two functions. The tests bring the module.
const FIRMWARE: Manifest = Manifest { build: BUILD, lent: &[0x0800_1235, 0x0800_4321], modules: &[] };

/// A card that gives up to `most` bytes at a time, and is pulled out at `gone`.
struct Card<'a> {
    left: &'a [u8],
    most: usize,
    gone: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Gone;

impl Source for Card<'_> {
    type Error = Gone;

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, Gone> {
        while beside() {}
        if self.gone.is_some_and(|gone| self.left.len() <= gone) {
            return Err(Gone);
        }
        let count = into.len().min(self.most).min(self.left.len());
        let (now, left) = self.left.split_at(count);
        into[..count].copy_from_slice(now);
        self.left = left;
        Ok(count)
    }
}

/// An address at the start, the number of a function of the firmware, and an address so far from it that a single step does
/// not get there.
fn module() -> (Listed, Vec<u8>) {
    let mut image = vec![0xA5; 40_008];
    image[0..4].copy_from_slice(&0x10u32.to_le_bytes());
    image[8..12].copy_from_slice(&1u32.to_le_bytes());
    image[40_000..40_004].copy_from_slice(&0x24u32.to_le_bytes());
    let mut moves = Vec::new();
    Moves::Whole.write(0, |word| moves.extend(word.to_le_bytes()));
    Moves::Lent.write(8, |word| moves.extend(word.to_le_bytes()));
    Moves::Whole.write(39_992, |word| moves.extend(word.to_le_bytes()));
    let file = [&header(BUILD, [1, 2, 3])[..], &image, &moves].concat();
    let hash = sha256(&[&file]);
    let lengths = Lengths::new(image.len(), 0, 24, moves.len()).expect("it is short");
    (Listed::new("test", &hash, lengths), file)
}

fn load(listed: &Listed, card: Card<'_>) -> Result<Vec<u8>, Refusal<Gone>> {
    let mut memory = vec![0xFF; listed.room()];
    let mut card = card;
    read(&FIRMWARE, listed, &mut card, &mut memory, BASE).map(|()| memory)
}

fn whole(file: &[u8]) -> Card<'_> {
    Card { left: file, most: usize::MAX, gone: None }
}

#[test]
fn a_module_is_the_same_however_small_the_pieces_are() {
    let (listed, file) = module();
    for most in [1, 3, 512, usize::MAX] {
        let memory = load(&listed, Card { most, ..whole(&file) }).unwrap();
        let word = |at: usize| u32::from_le_bytes(memory[at..at + 4].try_into().unwrap());
        assert_eq!([word(0), word(40_000)], [BASE + 0x10, BASE + 0x24]);
        assert_eq!(word(8), FIRMWARE.lent[1]);
        assert!(memory[12..40_000].iter().all(|byte| *byte == 0xA5));
        assert_eq!(memory[40_008..], [0; 24]);
    }
}

#[test]
fn no_other_file_is_taken_for_it() {
    let (listed, file) = module();
    // All of the header and of the moves, and some of the image.
    let places = || (0..HEADER + 8).chain((100..40_000).step_by(997)).chain(file.len() - 16..file.len());
    for at in places() {
        assert_eq!(load(&listed, whole(&file[..at])), Err(Refusal::Cut), "{at}");
        assert_eq!(
            load(&listed, Card { gone: Some(file.len() - at), ..whole(&file) }),
            Err(Refusal::Unread(Gone)),
            "{at}"
        );
        for bit in 0..8 {
            let mut other = file.clone();
            other[at] ^= 1 << bit;
            let is_build = (8..24).contains(&at);
            let why = if is_build { Refusal::OtherBuild([1, 2, 3]) } else { Refusal::Changed };
            assert_eq!(load(&listed, whole(&other)), Err(why), "{at}");
        }
    }
    assert_eq!(load(&listed, whole(&[&file[..], &[0]].concat())), Err(Refusal::Changed));
}
