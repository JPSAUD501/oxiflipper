// SPDX-License-Identifier: GPL-3.0-only

//! Whole readings: one device is a card of each family, and another one reads it, each through a chip of its own. The
//! chips are the model of `talk.rs`.

mod model;

use model::{Door, chip, meet, world};
use oxiflipper_felica::LiteBlock;
use oxiflipper_nfc::{Card, Protocol, Reader, a, file::load};
use oxiflipper_slix::{Nxp, Opening, Slix};
use oxiflipper_st25r3916::Guise;
use oxiflipper_ultralight::{Counters, Model};

fn read(guise: &Guise, card: &mut dyn Card, reader: &mut dyn Reader) {
    let world = world();
    let (reader_door, card_door): (Door, Door) = (chip(&world), chip(&world));
    meet((&reader_door, reader), (&card_door, guise, card));
    assert!(reader_door.is_at_rest() && card_door.is_at_rest());
}

#[test]
fn every_tag_of_type_2() {
    for model in Model::ALL {
        let mut card = oxiflipper_ultralight::Card::new();
        card.renew(model, false, [1, 2, 3, 4, 5, 6]);
        for (count, at) in model.user_pages().into_iter().flatten().enumerate() {
            card.set(at, [count as u8, (count >> 8) as u8, 1, 2]);
        }
        let mut read_card = oxiflipper_ultralight::Card::new();
        let mut reader = a::Reader::new(oxiflipper_ultralight::Reading::new(&mut read_card));
        let guise = Guise::A(card.identity);
        read(&guise, &mut a::Chip::new(card.identity, oxiflipper_ultralight::Emulated::new(&mut card, 7)), &mut reader);
        assert_eq!(reader.result(), Some(Ok(())), "{model:?}");
        assert_eq!((read_card.model(), read_card.version), (model, card.version));
        for at in model.user_pages().into_iter().flatten() {
            assert_eq!(read_card.page(at), card.page(at), "{model:?} {at}");
        }
        assert!(model.counters() != Counters::Three || read_card.counters == card.counters);
    }
}

#[test]
fn a_felica_lite() {
    let blocks: String = (LiteBlock::all().zip(0..))
        .map(|(block, at)| {
            // Anybody reads the pads when this one is as it is in a new card.
            let data = match block {
                LiteBlock::Mc => format!(" FF FF FF 00 07{}", " 00".repeat(11)),
                _ => format!(" {:02X}", at + 1).repeat(16),
            };
            format!("Block {at}: 00 00{data}\n")
        })
        .collect();
    let file = [
        "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa\nUID: 01 02 03 04 05 06 07 08\n",
        "Data format version: 2\nManufacture id: 01 02 03 04 05 06 07 08\n",
        "Manufacture parameter: 00 F1 00 00 00 01 43 00\nBlocks total: 28\nBlocks read: 28\n",
        &blocks,
    ];
    let mut card = oxiflipper_felica::Card::<[u8; 1000]>::new();
    let mut loading = oxiflipper_felica::Loading::new(&mut card);
    load(file.concat().as_bytes(), Protocol::Felica, &mut loading).expect("a right file");
    let theirs = card.clone();

    let mut read_card = oxiflipper_felica::Card::<[u8; 1000]>::new();
    let mut reader = oxiflipper_felica::Reader::new(oxiflipper_felica::Reading::new(&mut read_card));
    let mut chip = oxiflipper_felica::Chip::new(&mut card, 7);
    let system = chip.system().expect("a Lite has one").to_be_bytes();
    let guise = Guise::F { system, number: theirs.identity.idm, abilities: theirs.identity.pmm };
    read(&guise, &mut chip, &mut reader);
    assert_eq!(reader.result(), Some(Ok(())));
    assert_eq!((read_card.identity, read_card.is_whole()), (theirs.identity, true));
    for block in LiteBlock::all().filter(|block| matches!(block, LiteBlock::Pad(_))) {
        assert_eq!(read_card.block(block), theirs.block(block), "{block}");
    }
}

#[test]
fn a_slix2() {
    let mut card = oxiflipper_iso15693::Card::<[u8; 480]>::new();
    card.uid = [0xE0, 0x04, 0x01, 0x08, 1, 2, 3, 4];
    (card.dsfid, card.afi, card.ic) = (Some(0), Some(0), Some(1));
    card.format(80, 4);
    assert!((0..80).all(|at| card.write(at, &[at as u8, 1, 2, 3])));
    let mut slix = Slix::new();
    slix.signature = Some([7; 32]);
    let theirs = card.clone();
    let model = oxiflipper_slix::Model::of(card.uid).expect("a SLIX2");

    let (mut read_card, mut read_slix) = (oxiflipper_iso15693::Card::<[u8; 480]>::new(), Slix::new());
    let reading = oxiflipper_slix::Reading::new(&mut read_card, &mut read_slix);
    let mut reader = oxiflipper_slix::Reader::looking_for(Opening::default(), reading);
    let mut chip = oxiflipper_slix::Chip::with(&mut card, Nxp::new(model, &mut slix, 7));
    read(&Guise::V, &mut chip, &mut reader);
    assert_eq!(reader.result(), Some(Ok(())));
    assert_eq!((read_card, read_slix.signature), (theirs, Some([7; 32])));
}
