// SPDX-License-Identifier: GPL-3.0-only

//! Files with FeliCa cards, and the proofs of a Lite, against what Momentum makes of them.

use oxiflipper_felica::{Card, Kind, LiteBlock, Loading, Proof, Purse, ROOM_OF_LITE, Saving, Sort};
use oxiflipper_files::{Error, Fault};
use oxiflipper_golden::open;
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{load, save};

const START: &str = "Filetype: Flipper NFC device\nVersion: 4\n";

type Room = Card<[u8; 1000]>;

fn text(card: &Card) -> String {
    let saving = Saving::new(card);
    let mut writer = save(&saving);
    let mut text = Vec::new();
    let mut piece = [0; 7];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn opened<const ROOM: usize>(file: &[u8]) -> Result<Card<[u8; ROOM]>, Error> {
    let mut card = Card::new();
    load(file, Protocol::Felica, &mut Loading::new(&mut card)).map(|_| card)
}

/// What Momentum saves, without the comment that both always write.
fn without_types(file: &str) -> String {
    file.split_inclusive('\n').filter(|line| !line.starts_with("# Device type can be")).collect()
}

fn recorded(golden: &str, name: &str) -> (Vec<u8>, String) {
    let golden = open(golden);
    let case = golden.cases().iter().find(|case| case.name() == name).expect("it is there");
    let saved = String::from_utf8(case.quoted("saved")).expect("it is text");
    (case.quoted("file"), format!("{START}{saved}"))
}

#[test]
fn a_card_is_saved_as_momentum_saves_it() {
    for (golden, name) in [("nfc/files", "FeliCa Standard"), ("nfc/captures", "Felica")] {
        let (file, saved) = recorded(golden, name);
        let card: Room = opened(&file).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert!(card.is_whole(), "{name}");
        let ours = text(&card);
        assert_eq!(without_types(&ours), saved, "{name}");
        assert_eq!(opened(ours.as_bytes()), Ok(card), "{name}, opened again");
    }
}

/// What a card can prove, against Momentum with the same keys and challenges.
#[test]
fn the_proofs_are_those_of_momentum() {
    let golden = open("nfc/felica");
    for case in golden.cases() {
        let parts: Vec<Vec<u8>> = case
            .name()
            .split(' ')
            .map(|hex| {
                let digits: Vec<char> = hex.chars().collect();
                let byte = |pair: &[char]| u8::from_str_radix(&pair.iter().collect::<String>(), 16).expect("a byte");
                digits.chunks(2).map(byte).collect()
            })
            .collect();
        let [key, challenge, count, blocks, data] = &parts[..] else { panic!("{}", case.name()) };
        let whole = |bytes: &[u8]| <[u8; 16]>::try_from(bytes).expect("a block");
        let proof = Proof::new(&whole(key), &whole(challenge));
        assert_eq!(proof.session_key()[..], case.hex("session_key"), "{}", case.name());
        // The proof is one more block that was asked for, the last one.
        let numbers = [&blocks[..], &[LiteBlock::MacA.number()]].concat();
        assert_eq!(proof.of_read(&numbers, data)[..], case.hex("read_mac"), "{}", case.name());
        let count = [count[0], count[1], count[2]];
        // Momentum only writes the state with a proof.
        let written = proof.of_write(count, LiteBlock::State, &whole(&data[..16]));
        assert_eq!(written[..], case.hex("write_mac"), "{}", case.name());
    }
}

#[test]
fn blocks_that_are_not_in_a_file_are_missing() {
    let (file, _) = recorded("nfc/captures", "Felica");
    let file = String::from_utf8(file).expect("it is text");
    let without: String = file.split_inclusive('\n').filter(|line| !line.starts_with("Block 5:")).collect();
    let card: Card<[u8; ROOM_OF_LITE]> = opened(without.as_bytes()).expect("the others are fine");
    assert_eq!(card.kind(), Kind::Lite);
    assert!(card.missing().eq([LiteBlock::Pad(5)]));
    let ours = text(&card);
    assert!(ours.ends_with("\nBlocks not read: 5\n"));
    assert_eq!(opened(ours.as_bytes()), Ok(card));
}

#[test]
fn what_is_missing_of_a_standard_is_in_the_file() {
    let (file, _) = recorded("nfc/files", "FeliCa Standard");
    let file = String::from_utf8(file).expect("it is text");
    let cut = |changed: String| {
        let card: Room = opened(changed.as_bytes()).expect("the rest is fine");
        assert!(!card.is_whole());
        assert_eq!(opened(text(&card).as_bytes()), Ok(card.clone()), "opened again");
        card
    };
    // A service that the file counts and does not have.
    let card = cut(file.replace("Service found: 3", "Service found: 4"));
    assert!(card.systems().next().is_some_and(|system| !system.is_listed()));

    // Memory for the areas and the services, and for some of the blocks.
    let blocks: String = (0..30)
        .map(|at| {
            let data = "07 ".repeat(16);
            format!("Block {at:04X}: | Service code 008B | Block index {at:02X} | Data: {data}|\n")
        })
        .collect();
    let (start, _) = file.split_once("Public blocks").expect("it has them");
    let large = format!("{start}Public blocks read: 30\n{blocks}");
    let card: Card<[u8; ROOM_OF_LITE]> = opened(large.as_bytes()).expect("what fits is fine");
    let system = card.systems().next().expect("there is one");
    assert!((1..30).contains(&system.blocks().count()));
    assert!(system.unread().any(|service| service.code == 0x008B));
}

#[test]
fn a_fault_says_where_it_is() {
    let fault = |rest: &str| {
        let file = format!("{START}Device type: FeliCa\nUID: 01 02 03 04 05 06 07 08\n{rest}");
        opened::<1000>(file.as_bytes()).err()
    };
    let who = "Data format version: 2\nManufacture id: 01 02 03 04 05 06 07 08\n";
    assert_eq!(fault(who), Some(Error { line: 6, fault: Fault::Missing("Manufacture parameter") }));
    let standard = format!("{who}Manufacture parameter: 01 20 00 00 00 00 00 00\nSystem found: 1\nSystem 00: ");
    assert_eq!(fault(&format!("{standard}none\n")), Some(Error { line: 9, fault: Fault::Unknown }));
    let block = "0003\nPublic blocks read: 1\nBlock 0000: | Service code 008B | Block index 00 | Data: 00 01 |\n";
    assert_eq!(fault(&format!("{standard}{block}")), Some(Error { line: 11, fault: Fault::Unknown }));
}

/// The table of the FeliCa user's manual.
#[test]
fn a_service_says_what_it_is_for() {
    let sort = |code| oxiflipper_felica::Service { code, is_read: false }.sort();
    assert_eq!(sort(0x1009), Sort::Random { is_read_only: false });
    assert_eq!(sort(0x090B), Sort::Random { is_read_only: true });
    assert_eq!(sort(0x090F), Sort::Cyclic { is_read_only: true });
    assert_eq!(sort(0x0810), Sort::Purse(Purse::Direct));
    assert_eq!(sort(0x0816), Sort::Purse(Purse::ReadOnly));
}
