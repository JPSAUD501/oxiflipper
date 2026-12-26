// SPDX-License-Identifier: GPL-3.0-only

//! Reads the cards that Linux and Momentum wrote for the tests of `crates/storage`, which say how they were made.

use std::collections::BTreeMap;

use oxiflipper_pretend::run;
use oxiflipper_rescue::{Disk, Trouble};
use oxiflipper_storage::{BLOCK, Block, Blocks, Fault};
use proptest::prelude::*;

const CARDS: [(&str, &[u8]); 5] = [
    ("fat12", include_bytes!("../../storage/tests/files/cards/fat12.card")),
    ("fat32", include_bytes!("../../storage/tests/files/cards/fat32.card")),
    ("exfat", include_bytes!("../../storage/tests/files/cards/exfat.card")),
    ("momentum-fat16", include_bytes!("../../storage/tests/files/cards/momentum-fat16.card")),
    ("momentum-exfat", include_bytes!("../../storage/tests/files/cards/momentum-exfat.card")),
];

#[derive(Clone)]
struct Image {
    blocks: BTreeMap<u32, Block>,
    count: u32,
}

impl Image {
    /// How many blocks there are, and then each one that is not zeros, with its number.
    fn load(bytes: &[u8]) -> Self {
        let (count, rest) = bytes.split_first_chunk::<4>().expect("a count");
        let blocks = rest.as_chunks::<{ 4 + BLOCK }>().0.iter().map(|chunk| {
            let (number, block) = chunk.split_first_chunk::<4>().expect("a number");
            (u32::from_le_bytes(*number), block.try_into().expect("a block"))
        });
        Self { blocks: blocks.collect(), count: u32::from_le_bytes(*count) }
    }
}

impl Blocks for Image {
    async fn start(&mut self) -> Result<(), Fault> {
        Ok(())
    }

    fn count(&self) -> u32 {
        self.count
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        for (number, block) in (first..).zip(into) {
            if number >= self.count {
                return Err(Fault::Damaged);
            }
            *block = self.blocks.get(&number).copied().unwrap_or([0; BLOCK]);
        }
        Ok(())
    }

    async fn write(&mut self, _: u32, _: &[Block]) -> Result<(), Fault> {
        unreachable!("it only reads")
    }

    async fn zero(&mut self, _: u32, _: u32) -> Result<(), Fault> {
        unreachable!("it only reads")
    }
}

fn read(card: &Image, path: &str) -> Result<Vec<u8>, Trouble> {
    run(async {
        let mut disk = Disk::mount(card.clone()).await?;
        let node = disk.find(path).await?;
        let mut bytes = vec![0; 20_000];
        let count = disk.read(&node, &mut bytes).await?;
        bytes.truncate(count);
        Ok(bytes)
    })
}

/// What the lab wrote.
fn text(seed: u8, length: usize) -> Vec<u8> {
    (0..).flat_map(|line: u32| format!("{seed:03} line {line:06}\n").into_bytes()).take(length).collect()
}

#[test]
fn every_file_that_others_wrote_is_found_and_read() {
    for (name, bytes) in CARDS {
        let card = Image::load(bytes);
        for (path, seed, length) in [
            ("/keep.txt", 1, 5000),
            ("a remote with a long name.ir", 2, 3000),
            ("/dir/keep too.txt", 3, 7000),
            ("/Portão é aqui.sub", 4, 1000),
            ("/ñandú.nfc", 5, 600),
            ("/nothing", 6, 0),
            ("/DIR/uma pasta com nome bem longo/FIM.txt", 7, 512),
            // These two were written in turns, so neither is in one piece.
            ("/pieces a.bin", 8, 9000),
            ("/pieces b.bin", 9, 9000),
            ("/last.txt", 10, 100),
        ] {
            assert!(read(&card, path) == Ok(text(seed, length)), "{path} on {name}");
        }
        for path in ["/keep.tx", "/keep.txt2", "/keep", "/dir/keep.txt", "/keep.txt/a", "/pieces", "/", "/empty/a"] {
            assert_eq!(read(&card, path).err(), Some(Trouble::NotFound), "{path} on {name}");
        }
    }
}

#[test]
fn a_folder_can_be_gone_through() {
    for (name, bytes) in CARDS {
        let folders = run(async {
            let mut disk = Disk::mount(Image::load(bytes)).await.expect("a card");
            let (mut root, mut folders) = (disk.root(), 0);
            while let Some(node) = disk.next(&mut root, None).await.expect("a folder") {
                folders += usize::from(node.is_folder);
            }
            folders
        });
        assert!(folders >= 2, "{folders} on {name}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// A card can say anything. This ends, and does not leave the card.
    #[test]
    fn a_card_that_makes_no_sense_is_no_trap(
        card in 0..CARDS.len(),
        changes in prop::collection::vec((any::<prop::sample::Index>(), 0..BLOCK, any::<u8>()), 1..40),
    ) {
        let mut card = Image::load(CARDS[card].1);
        let numbers: Vec<u32> = card.blocks.keys().copied().collect();
        for (block, at, value) in changes {
            // The first ones say where everything is.
            let number = numbers[block.index(numbers.len().min(24))];
            card.blocks.get_mut(&number).expect("a block")[at] = value;
        }
        for path in ["/keep.txt", "/dir/uma pasta com nome bem longo/fim.txt", "/pieces b.bin", "/not there"] {
            _ = read(&card, path);
        }
    }
}
