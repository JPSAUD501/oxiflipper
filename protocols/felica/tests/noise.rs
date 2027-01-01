// SPDX-License-Identifier: GPL-3.0-only

//! Our reader and our cards with each other, through air that loses and damages what they say. That they agree proves
//! nothing about other cards: `momentum.rs` is for that.

use oxiflipper_felica::{
    Card, Chip, Identity, Kind, LiteBlock, Loading, Login, Proof, Reader, Reading, Saving, Trust, Writing,
};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Card as _, Checksum, Cycles, Dialog, Frame, Protocol, Reply, Technology, Trouble};
use proptest::prelude::*;

type Room = Card<[u8; 1000]>;

const KEY: [u8; 16] = *b"the key of a tag";
const CHALLENGE: [u8; 16] = *b"never seen again";
const LOGIN: Login = Login { key: KEY, challenge: CHALLENGE };

const LITE_S: [u8; 8] = [0x00, 0xF1, 0x00, 0x00, 0x00, 0x01, 0x43, 0x00];
const LITE: [u8; 8] = [0x00, 0xF0, 0x00, 0x00, 0x02, 0x06, 0x03, 0x00];

fn lite(pmm: [u8; 8], idm: [u8; 8]) -> Room {
    let mut lines = vec![
        "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa".to_string(),
        format!("UID: {}", hex(&idm)),
        "Data format version: 2".to_string(),
        format!("Manufacture id: {}", hex(&idm)),
        format!("Manufacture parameter: {}", hex(&pmm)),
        "Blocks total: 28\nBlocks read: 28".to_string(),
    ];
    for (at, block) in LiteBlock::all().enumerate() {
        let data = match block {
            LiteBlock::Pad(at) => [at + 1; 16],
            LiteBlock::Id | LiteBlock::DId => std::array::from_fn(|at| *idm.iter().chain(&pmm).nth(at).expect("16")),
            LiteBlock::SysC => first(&[0x88, 0xB4]),
            LiteBlock::Ck => KEY,
            LiteBlock::Mc => first(&[0xFF, 0xFF, 0xFF, 0x00, 0x07]),
            _ => [0; 16],
        };
        lines.push(format!("Block {at}: 00 00 {}", hex(&data)));
    }
    opened(&(lines.join("\n") + "\n"))
}

fn first(start: &[u8]) -> [u8; 16] {
    std::array::from_fn(|at| start.get(at).copied().unwrap_or_default())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

fn opened(file: &str) -> Room {
    let mut card = Card::new();
    load(file.as_bytes(), Protocol::Felica, &mut Loading::new(&mut card)).unwrap_or_else(|error| panic!("{error:?}"));
    card
}

/// Two systems, with a service that needs a key.
fn standard() -> Room {
    let block = |at: u8, service: &str, number: u8| {
        format!(
            "Block {at:04X}: | Service code {service} | Block index {number:02X} | Data: {} |\n",
            hex(&[at + 1; 16])
        )
    };
    opened(&[
        "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa\nUID: 01 01 02 03 04 05 06 07\n",
        "Data format version: 2\nManufacture id: 01 01 02 03 04 05 06 07\n",
        "Manufacture parameter: 01 20 00 00 00 00 00 00\nSystem found: 2\nSystem 00: 0003\n",
        "Area found: 2\nArea 000: | Code 0000 | Services #000-#000 |\nArea 001: | Code 1000 | Services #001-#002 |\n",
        "Service found: 3\nService 000: | Code 008B |\nService 001: | Code 1008 |\nService 002: | Code 100F |\n",
        "Public blocks read: 3\n",
        &block(0, "008B", 0),
        &block(1, "100F", 0),
        &block(2, "100F", 1),
        "System 01: FE00\nArea found: 1\nArea 000: | Code 0000 | Services #000-#000 |\n",
        "Service found: 1\nService 000: | Code 200B |\nPublic blocks read: 2\n",
        &block(0, "200B", 0),
        &block(1, "200B", 1),
    ].concat())
}

fn data(card: &Card, block: LiteBlock) -> [u8; 16] {
    *card.block(block).expect("it is known").data
}

fn talk<D: Dialog<Identity>>(
    mut reader: Reader<D>,
    chip: &mut Chip<'_>,
    harm: impl FnMut(&Frame) -> Harm,
) -> Reader<D> {
    assert!(meet(&mut reader, &mut [(Technology::F, chip)], harm, 20_000));
    reader
}

fn harm() -> impl Strategy<Value = Harm> {
    prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..400_usize).prop_map(Harm::Flip)]
}

/// What the card answers to a question, both without their length and checksum.
fn answer(chip: &mut Chip<'_>, question: &[u8]) -> Option<Vec<u8>> {
    let mut frame = Frame::new();
    frame.push(question.len() as u8 + 1);
    frame.extend(question);
    frame.push_checksum(Checksum::F);
    match chip.heard(&frame) {
        Reply::Send { frame, .. } => Some(frame.checked(Checksum::F).expect("a right one")[1..].to_vec()),
        _ => None,
    }
}

/// What a Lite says about writing this, with a proof that counts from here.
fn write(chip: &mut Chip<'_>, block: LiteBlock, data: [u8; 16], proof: Option<(&Proof, [u8; 3])>) -> [u8; 2] {
    let idm = chip.card().identity.idm;
    let mut question = vec![0x08];
    question.extend(idm);
    question.extend([1, 0x09, 0x00, 1 + u8::from(proof.is_some()), 0x80, block.number()]);
    if proof.is_some() {
        question.extend([0x80, LiteBlock::MacA.number()]);
    }
    question.extend(data);
    if let Some((proof, count)) = proof {
        question.extend(proof.of_write(count, block, &data));
        question.extend(first(&count)[..8].to_vec());
    }
    let answer = answer(chip, &question).expect("it says something");
    [answer[9], answer[10]]
}

#[test]
fn a_lite_is_read() {
    let mut theirs = lite(LITE_S, [1, 2, 3, 4, 5, 6, 7, 8]);
    let known = theirs.clone();
    let mut chip = Chip::new(&mut theirs, 7);
    let mut card = Room::new();
    let reader = talk(Reader::new(Reading::new(&mut card)), &mut chip, |_| Harm::None);
    assert_eq!((reader.result(), reader.dialog().trust()), (Some(Ok(())), Trust::None));
    assert!(card.is_whole());
    assert_eq!(card.identity, known.identity);
    for block in LiteBlock::all().filter(|block| !matches!(block, LiteBlock::Ck | LiteBlock::MacA)) {
        assert_eq!(card.block(block), known.block(block), "{block}");
    }
    // The key is never said, and there is no proof without a challenge.
    assert_eq!(data(&card, LiteBlock::Ck), [0; 16]);
    assert_eq!(card.block(LiteBlock::MacA).map(|block| block.status), Some([1, 0xB2]));
}

#[test]
fn whoever_has_the_key_reads_more() {
    let mut theirs = lite(LITE_S, [1, 2, 3, 4, 5, 6, 7, 8]);
    let mut chip = Chip::new(&mut theirs, 7);
    // Block 5 is only for who is logged in.
    let closed = first(&[0xFF, 0xFF, 0xFF, 0x00, 0x07, 0x00, 0x20]);
    assert_eq!(write(&mut chip, LiteBlock::Mc, closed, None), [0, 0]);
    chip.field_lost();

    for (login, trust, status) in [
        (None, Trust::None, [1, 0xB1]),
        (Some(Login { key: [1; 16], ..LOGIN }), Trust::WrongKey, [1, 0xB1]),
        (Some(LOGIN), Trust::LoggedIn, [0, 0]),
    ] {
        chip.field_lost();
        let mut card = Room::new();
        let reader = talk(Reader::new(Reading::with(&mut card, login)), &mut chip, |_| Harm::None);
        assert_eq!((reader.result(), reader.dialog().trust()), (Some(Ok(())), trust));
        assert_eq!(card.block(LiteBlock::Pad(5)).map(|block| block.status), Some(status));
        // The key is what was typed only when the card proved that it is right.
        let key = if trust == Trust::LoggedIn { KEY } else { [0; 16] };
        assert_eq!(data(&card, LiteBlock::Ck), key);
    }
}

/// The older chip proves who it is in another block, and believes nobody.
#[test]
fn an_old_lite_only_proves_that_it_is_genuine() {
    let mut theirs = lite(LITE, [1, 2, 3, 4, 5, 6, 7, 8]);
    let mut chip = Chip::new(&mut theirs, 7);
    for (key, trust) in [(KEY, Trust::Genuine), ([1; 16], Trust::WrongKey)] {
        let mut card = Room::new();
        let login = Login { key, ..LOGIN };
        let reader = talk(Reader::new(Reading::with(&mut card, Some(login))), &mut chip, |_| Harm::None);
        assert_eq!((reader.result(), reader.dialog().trust()), (Some(Ok(())), trust));
    }
}

#[test]
fn data_goes_to_another_lite() {
    let from = lite(LITE_S, [1; 8]);
    let mut on = lite(LITE_S, [2; 8]);
    let mut chip = Chip::new(&mut on, 7);
    assert_eq!(write(&mut chip, LiteBlock::Pad(3), [9; 16], None), [0, 0]);
    assert_eq!(write(&mut chip, LiteBlock::Pad(4), [9; 16], None), [0, 0]);
    // The fourth only takes what has a proof, and the fifth takes nothing any more.
    let permissions = first(&[0xDF, 0xFF, 0xFF, 0x00, 0x07, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10]);
    assert_eq!(write(&mut chip, LiteBlock::Pad(5), [9; 16], None), [0, 0]);
    assert_eq!(write(&mut chip, LiteBlock::Mc, permissions, None), [0, 0]);
    chip.field_lost();

    let reader = talk(Reader::new(Writing::new(&from, None)), &mut chip, |_| Harm::None);
    let outcome = reader.dialog().outcome();
    assert_eq!(reader.result(), Some(Ok(())));
    assert_eq!((outcome.written, outcome.same, outcome.failed, outcome.first), (1, 11, 2, Some(LiteBlock::Pad(4))));

    let reader = talk(Reader::new(Writing::new(&from, Some(LOGIN))), &mut chip, |_| Harm::None);
    let outcome = reader.dialog().outcome();
    assert_eq!((outcome.written, outcome.same, outcome.failed, outcome.first), (1, 12, 1, Some(LiteBlock::Pad(5))));
    assert_eq!(data(chip.card(), LiteBlock::Pad(4)), [5; 16]);
    assert_eq!(chip.card().identity.idm, [2; 8]);
}

#[test]
fn a_standard_is_no_place_for_a_lite() {
    let from = lite(LITE_S, [1; 8]);
    let mut on = standard();
    let reader = talk(Reader::new(Writing::new(&from, None)), &mut Chip::new(&mut on, 7), |_| Harm::None);
    assert_eq!(reader.result(), Some(Err(Trouble::OtherKind)));
}

/// The card counts what the reader believes to be lost, and refuses the same proof a second time.
#[test]
fn any_one_frame_can_be_lost_in_a_login() {
    let mut theirs = lite(LITE_S, [1; 8]);
    let mut chip = Chip::new(&mut theirs, 7);
    // A login is only believed with a proof.
    let strict = first(&[0xFF, 0xFF, 0xFF, 0x00, 0x07, 0, 0, 0, 0, 0, 0, 0, 1]);
    assert_eq!(write(&mut chip, LiteBlock::Mc, strict, None), [0, 0]);
    for lost in 0..80 {
        chip.field_lost();
        let (mut card, mut count) = (Room::new(), 0);
        let reader = talk(Reader::new(Reading::with(&mut card, Some(LOGIN))), &mut chip, |_| {
            count += 1;
            if count == lost { Harm::Lose } else { Harm::None }
        });
        assert_eq!((reader.result(), reader.dialog().trust()), (Some(Ok(())), Trust::LoggedIn), "without {lost}");
        assert_eq!(data(&card, LiteBlock::Ck), KEY);
    }
}

/// A card that did it and was not heard refuses the same proof, and has the data.
#[test]
fn any_one_frame_can_be_lost_in_a_writing() {
    let from = lite(LITE_S, [1; 8]);
    for lost in 0..80 {
        let mut on = lite(LITE_S, [2; 8]);
        let mut chip = Chip::new(&mut on, 7);
        for at in 0..3 {
            assert_eq!(write(&mut chip, LiteBlock::Pad(at), [9; 16], None), [0, 0]);
        }
        chip.field_lost();
        let mut count = 0;
        let reader = talk(Reader::new(Writing::new(&from, Some(LOGIN))), &mut chip, |_| {
            count += 1;
            if count == lost { Harm::Lose } else { Harm::None }
        });
        let outcome = reader.dialog().outcome();
        assert_eq!((reader.result(), outcome.failed, outcome.first), (Some(Ok(())), 0, None), "without {lost}");
        for at in 0..3 {
            assert_eq!(data(chip.card(), LiteBlock::Pad(at)), [at + 1; 16], "without {lost}");
        }
    }
}

/// Whoever knows the old key gives a new one to a card that is closed, when its maker allowed that.
#[test]
fn a_closed_card_can_take_a_new_key() {
    let proof = Proof::new(&KEY, &CHALLENGE);
    for (allowed, with_proof) in [(0, [1, 0xA8]), (1, [0, 0])] {
        let mut card = lite(LITE_S, [1; 8]);
        let mut chip = Chip::new(&mut card, 7);
        let closed = first(&[0xFF, 0xFF, 0x00, 0x00, 0x07, allowed]);
        assert_eq!(write(&mut chip, LiteBlock::Mc, closed, None), [0, 0]);
        chip.field_lost();
        assert_eq!(write(&mut chip, LiteBlock::Rc, CHALLENGE, None), [0, 0]);
        assert_eq!(write(&mut chip, LiteBlock::Ck, [9; 16], None), [1, 0xA8]);
        assert_eq!(write(&mut chip, LiteBlock::Ck, [9; 16], Some((&proof, [1, 0, 0]))), with_proof);
    }
}

/// A proof is for one block, one count and one moment.
#[test]
fn a_proof_is_good_once() {
    let mut card = lite(LITE_S, [1; 8]);
    let mut chip = Chip::new(&mut card, 7);
    let proof = Proof::new(&KEY, &CHALLENGE);
    let pad = LiteBlock::Pad(0);
    assert_eq!(write(&mut chip, pad, [1; 16], Some((&proof, [0; 3]))), [2, 0xB2]);
    assert_eq!(write(&mut chip, LiteBlock::Rc, CHALLENGE, None), [0, 0]);
    assert_eq!(write(&mut chip, pad, [1; 16], Some((&proof, [0; 3]))), [0, 0]);
    assert_eq!(write(&mut chip, pad, [1; 16], Some((&proof, [0; 3]))), [2, 0xB2]);
    chip.field_lost();
    assert_eq!(write(&mut chip, pad, [1; 16], Some((&proof, [1, 0, 0]))), [2, 0xB2]);
}

/// The two numbers of REG only go down, and a permission that is taken away does not come back.
#[test]
fn what_only_goes_one_way() {
    let mut card = lite(LITE_S, [1; 8]);
    let mut chip = Chip::new(&mut card, 7);
    // It is all zeros, and nothing is lower.
    let ones = [1; 16];
    assert_eq!(write(&mut chip, LiteBlock::Reg, ones, None), [1, 0xA9]);
    assert_eq!(data(chip.card(), LiteBlock::Reg), [0; 16]);
    let last = std::array::from_fn(|at| if at < 8 { 0 } else { 5 });
    assert_eq!(write(&mut chip, LiteBlock::Reg, last, None), [0, 0]);
    assert_eq!(data(chip.card(), LiteBlock::Reg), last);

    let (open, closed) = (first(&[0xFF, 0xFF, 0xFF, 0x00, 0x07]), first(&[0xFE, 0xFF, 0xFF, 0x00, 0x07]));
    assert_eq!(write(&mut chip, LiteBlock::Mc, closed, None), [0, 0]);
    assert_eq!(write(&mut chip, LiteBlock::Mc, open, None), [0, 0]);
    chip.field_lost();
    assert_eq!(write(&mut chip, LiteBlock::Pad(0), ones, None), [0, 0], "it was given back in time");
    assert_eq!(write(&mut chip, LiteBlock::Mc, closed, None), [0, 0]);
    assert_eq!(write(&mut chip, LiteBlock::Pad(0), ones, None), [0, 0], "until the field is gone");
    chip.field_lost();
    assert_eq!(write(&mut chip, LiteBlock::Pad(0), ones, None), [1, 0xA8]);
    assert_eq!(write(&mut chip, LiteBlock::Mc, open, None), [0, 0]);
    chip.field_lost();
    assert_eq!(write(&mut chip, LiteBlock::Pad(0), ones, None), [1, 0xA8]);
}

#[test]
fn a_standard_is_read() {
    let mut theirs = standard();
    let known = theirs.clone();
    let mut chip = Chip::new(&mut theirs, 7);
    let mut card = Room::new();
    let reader = talk(Reader::new(Reading::new(&mut card)), &mut chip, |_| Harm::None);
    assert_eq!(reader.result(), Some(Ok(())));
    assert!(card.is_whole());
    assert_eq!(card.kind(), Kind::Standard);
    let of = |card: &Card| {
        card.systems()
            .map(|system| {
                (
                    system.code,
                    system.nodes().collect::<Vec<_>>(),
                    system.blocks().map(|block| (block.service, block.number, *block.data)).collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(of(&card), of(&known));
}

/// Two cards that both answer, each in the slot that it takes. The radio only hears the first one, and nothing when they
/// take the same one.
struct Two<'a, 'b>([&'b mut Chip<'a>; 2], Frame);

impl oxiflipper_nfc::Card for Two<'_, '_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let mut answers = self.0.iter_mut().filter_map(|chip| match chip.heard(frame) {
            Reply::Send { frame, after, .. } => Some((after, frame.clone())),
            _ => None,
        });
        let after = match (answers.next(), answers.next()) {
            (None, _) => return Reply::Silence,
            (Some((after, frame)), None) => {
                self.1 = frame;
                after
            }
            (Some(one), Some(other)) => {
                let (after, frame) = if one.0 <= other.0 { &one } else { &other };
                self.1 = frame.clone();
                if one.0 == other.0 {
                    self.1.push(0xFF);
                }
                *after
            }
        };
        Reply::Send { frame: &self.1, after, is_last: false }
    }

    fn field_lost(&mut self) {
        self.0.iter_mut().for_each(|chip| chip.field_lost());
    }
}

#[test]
fn one_of_two_cards_is_read() {
    let mut firsts = [0, 0];
    for seed in 1..200 {
        let (mut one, mut other) = (lite(LITE_S, [1; 8]), lite(LITE_S, [2; 8]));
        other.identity.pmm = LITE;
        let known = [one.clone(), other.clone()];
        let (mut one, mut other) = (Chip::new(&mut one, seed), Chip::new(&mut other, seed * 7919));
        let mut both = Two([&mut one, &mut other], Frame::new());
        let mut card = Room::new();
        let mut reader = Reader::new(Reading::new(&mut card));
        // It is chosen again halfway, and has to be the same one.
        let mut count = 0;
        let lose = |_: &Frame| {
            count += 1;
            if (30..33).contains(&count) { Harm::Lose } else { Harm::None }
        };
        assert!(meet(&mut reader, &mut [(Technology::F, &mut both)], lose, 20_000));
        if reader.result() != Some(Ok(())) {
            // Even 16 slots are the same one now and then.
            continue;
        }
        let which = usize::from(card.identity.idm[0]) - 1;
        firsts[which] += 1;
        assert_eq!(card.identity, known[which].identity);
        assert!(card.is_whole());
    }
    assert!(firsts[0] > 50 && firsts[1] > 50, "{firsts:?}");
}

fn text(card: &Card) -> String {
    let saving = Saving::new(card);
    let mut writer = save(&saving);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

/// Says no more than the card has, and is only called whole when it is all of it. The file says the same.
fn check(card: &Card, known: &Card) {
    let again = opened(&text(card));
    assert_eq!(text(&again), text(card));
    assert_eq!(again.is_whole(), card.is_whole());
    if !card.is_whole() {
        return;
    }
    // These are not said, or another one after a login.
    let is_own = |block: &LiteBlock| {
        !matches!(block, LiteBlock::Ck | LiteBlock::MacA | LiteBlock::Rc | LiteBlock::Wcnt | LiteBlock::State)
    };
    for block in LiteBlock::all().filter(is_own) {
        assert_eq!(card.block(block), known.block(block), "{block}");
    }
    let of = |card: &Card| {
        let systems = card.systems().map(|system| (system.code, system.nodes().count(), system.blocks().count()));
        systems.collect::<Vec<_>>()
    };
    assert_eq!(of(card), of(known));
}

/// This many answers to a command are broken.
fn broken(command: u8, mut count: usize) -> impl FnMut(&Frame) -> Harm {
    move |frame| {
        if count == 0 || frame.bytes().get(1) != Some(&(command + 1)) {
            return Harm::None;
        }
        count -= 1;
        Harm::Break
    }
}

/// A card that does not know the question is silent. One that is not has a list, even if nobody understands it.
#[test]
fn a_card_with_two_systems_is_none_with_one() {
    for (count, systems) in [(5, 2), (6, 1)] {
        let mut theirs = standard();
        let known = theirs.clone();
        let mut card = Room::new();
        let reader = Reader::new(Reading::new(&mut card));
        let reader = talk(reader, &mut Chip::new(&mut theirs, 7), broken(0x0C, count));
        assert_eq!(reader.result(), Some(Ok(())));
        assert_eq!((card.systems().count(), card.is_whole()), (systems, systems == 2));
        check(&card, &known);
    }
}

#[test]
fn what_is_refused_after_a_lost_login_is_not_known() {
    let mut theirs = lite(LITE_S, [1; 8]);
    let mut chip = Chip::new(&mut theirs, 7);
    // Block 5 is only for who is logged in.
    let closed = first(&[0xFF, 0xFF, 0xFF, 0x00, 0x07, 0x00, 0x20]);
    assert_eq!(write(&mut chip, LiteBlock::Mc, closed, None), [0, 0]);
    for (count, status) in [(5, Some([0, 0])), (100, None)] {
        chip.field_lost();
        let mut card = Room::new();
        let reader = Reader::new(Reading::with(&mut card, Some(LOGIN)));
        let reader = talk(reader, &mut chip, broken(0x08, count));
        assert_eq!(reader.result(), Some(Ok(())));
        assert_eq!(card.block(LiteBlock::Pad(5)).map(|block| block.status), status, "{count} losses");
        assert_eq!(card.is_whole(), status.is_some());
    }
}

/// Each time that it is woken the login begins again, and so does a block, but not for ever.
#[test]
fn a_card_that_stops_halfway_is_given_up() {
    let mut theirs = lite(LITE_S, [2; 8]);
    let mut chip = Chip::new(&mut theirs, 7);
    let mut card = Room::new();
    let reader = Reader::new(Reading::with(&mut card, Some(LOGIN)));
    let reader = talk(reader, &mut chip, broken(0x06, usize::MAX));
    assert_eq!((reader.result(), reader.dialog().trust()), (Some(Ok(())), Trust::None));

    chip.field_lost();
    assert_eq!(write(&mut chip, LiteBlock::Pad(3), [9; 16], None), [0, 0]);
    let from = lite(LITE_S, [1; 8]);
    let lose_writes = |frame: &Frame| if frame.bytes().get(1) == Some(&0x08) { Harm::Lose } else { Harm::None };
    let reader = talk(Reader::new(Writing::new(&from, None)), &mut chip, lose_writes);
    assert_eq!(reader.result(), Some(Err(Trouble::Silent)));
}

/// A file has two digits for the number of a block, and a card can have more.
#[test]
fn a_service_with_more_blocks_than_a_file_can_say_is_not_whole() {
    for count in [255, 256] {
        let start = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa\nUID: 01 01 02 03 04 05 06 07\n\
            Data format version: 2\nManufacture id: 01 01 02 03 04 05 06 07\n\
            Manufacture parameter: 01 20 00 00 00 00 00 00\nSystem found: 1\nSystem 00: 0003\nArea found: 0\n\
            Service found: 1\nService 000: | Code 008B |\n";
        let blocks = (0..count).map(|at| {
            format!("Block {at:04X}: | Service code 008B | Block index {at:02X} | Data: {} |\n", hex(&[at as u8; 16]))
        });
        let file = [start.to_string(), format!("Public blocks read: {count}\n")].into_iter().chain(blocks);
        let (mut theirs, mut card) = (Card::<[u8; 6000]>::new(), Card::<[u8; 6000]>::new());
        load(file.collect::<String>().as_bytes(), Protocol::Felica, &mut Loading::new(&mut theirs))
            .expect("it is right");
        let reader = talk(Reader::new(Reading::new(&mut card)), &mut Chip::new(&mut theirs, 7), |_| Harm::None);
        assert_eq!(reader.result(), Some(Ok(())));
        assert_eq!((card.systems().flat_map(|system| system.blocks()).count(), card.is_whole()), (count, count == 255));
    }
}

/// No card should have two, and nobody stops one that does.
#[test]
fn two_services_with_one_code_stay_two() {
    let mut file = text(&standard());
    file = file.replace("Code 1008", "Code 008B");
    let public = file.find("System 01").expect("it has two");
    file.insert_str(public, "Services not read: 008B 008B\n");
    let card = opened(&file);
    assert_eq!(text(&opened(&text(&card))), text(&card));
    assert_eq!(card.systems().map(|system| system.unread().count()).collect::<Vec<_>>(), [2, 0]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// However bad the air is, no fact is ever a wrong one.
    #[test]
    fn nothing_wrong_is_ever_believed(
        is_lite: bool,
        has_key: bool,
        harms in prop::collection::vec(prop_oneof![3 => Just(Harm::None), 1 => harm()], 0..200),
    ) {
        let mut theirs = if is_lite { lite(LITE_S, [1; 8]) } else { standard() };
        let known = theirs.clone();
        let mut chip = Chip::new(&mut theirs, 7);
        let mut card = Room::new();
        let mut harms = harms.into_iter();
        let reader = Reader::new(Reading::with(&mut card, has_key.then_some(LOGIN)));
        let reader = talk(reader, &mut chip, |_| harms.next().unwrap_or(Harm::None));
        prop_assert_ne!(reader.dialog().trust(), Trust::WrongKey);
        if let Some(found) = reader.identity() {
            prop_assert_eq!(*found, known.identity);
        }
        for at in 0..14 {
            let ours = card.block(LiteBlock::Pad(at));
            prop_assert!(ours.is_none() || ours == known.block(LiteBlock::Pad(at)));
        }
        for (ours, theirs) in card.systems().zip(known.systems()) {
            prop_assert_eq!(ours.code, theirs.code);
            prop_assert!(!ours.is_listed() || ours.nodes().count() == theirs.nodes().count());
            for service in ours.services() {
                let of = |system: &oxiflipper_felica::System<'_>| {
                    system.blocks().filter(|block| block.service == service.code).count()
                };
                prop_assert!(theirs.services().any(|other| other.code == service.code));
                prop_assert!(!service.is_read || of(&ours) == of(&theirs));
            }
            for block in ours.blocks() {
                prop_assert!(theirs.blocks().any(|other| other == block));
            }
        }
    }

    /// What is called whole is all that the card has. The harms are fewer than the times that a question is asked: nobody
    /// can tell a card that is silent from one of which every answer is lost.
    #[test]
    fn a_loss_is_no_answer(
        is_lite: bool,
        has_key: bool,
        harms in prop::collection::vec((0..120_usize, harm()), 0..6),
        leaves in prop::option::of(0..120_usize),
    ) {
        let mut theirs = if is_lite { lite(LITE_S, [1; 8]) } else { standard() };
        let known = theirs.clone();
        let mut chip = Chip::new(&mut theirs, 7);
        let mut card = Room::new();
        let mut at = 0;
        let reader = Reader::new(Reading::with(&mut card, has_key.then_some(LOGIN)));
        let reader = talk(reader, &mut chip, |_| {
            at += 1;
            if leaves.is_some_and(|leaves| at > leaves) {
                return Harm::Lose;
            }
            harms.iter().find(|(place, _)| *place == at).map_or(Harm::None, |(_, harm)| *harm)
        });
        let is_found = reader.identity().is_some();
        if is_found {
            check(&card, &known);
        }
    }

    /// Whatever is in the field, a card neither stops nor says anything longer than a frame, also one whose memory has
    /// nothing in it that makes sense.
    #[test]
    fn a_card_takes_any_frame(
        is_lite: bool,
        permissions: [u8; 16],
        frames in prop::collection::vec((0..8_u8, 0..3_u8, prop::collection::vec(any::<u8>(), 0..60)), 1..60),
    ) {
        let mut card = if is_lite { lite(LITE_S, [1; 8]) } else { standard() };
        let mut chip = Chip::new(&mut card, 7);
        if is_lite {
            write(&mut chip, LiteBlock::Mc, permissions, None);
            chip.field_lost();
        }
        let idm = chip.card().identity.idm;
        for (command, sort, rest) in frames {
            let mut question = vec![command * 2];
            question.extend(idm);
            match (sort, rest.first()) {
                (1, Some(count)) => {
                    question.extend([1, 0x0B, 0, count % 5]);
                    rest[1..].iter().for_each(|number| question.extend([0x80, *number]));
                }
                (2, Some(number)) => {
                    let known: Vec<LiteBlock> = LiteBlock::all().collect();
                    let block = known[usize::from(*number) % known.len()];
                    question.extend([1, 0x09, 0, 1, 0x80, block.number()]);
                    question.extend(first(&rest));
                }
                _ => question.extend(&rest),
            }
            answer(&mut chip, &question);
            chip.heard(&Frame::new());
        }
    }

    /// A reader believes nothing of a card that only says nonsense, and comes to an end.
    #[test]
    fn a_reader_takes_any_answer(
        is_lite: bool,
        answers in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..40), 1..30),
    ) {
        struct Nonsense(Vec<Vec<u8>>, usize, [u8; 8], Frame);
        impl oxiflipper_nfc::Card for Nonsense {
            fn heard(&mut self, frame: &Frame) -> Reply<'_> {
                let Some(question) = frame.checked(Checksum::F) else { return Reply::Silence };
                self.3.clear();
                let mut answer = vec![question[1] + 1];
                if question[1] == 0 {
                    answer.extend([1; 8]);
                    answer.extend(self.2);
                } else {
                    answer.extend(&question[2..10]);
                    answer.extend(&self.0[self.1 % self.0.len()]);
                    self.1 += 1;
                }
                self.3.push(answer.len() as u8 + 1);
                self.3.extend(&answer);
                self.3.push_checksum(Checksum::F);
                Reply::Send { frame: &self.3, after: Cycles(33_000), is_last: false }
            }
            fn field_lost(&mut self) {}
        }
        let pmm = if is_lite { LITE_S } else { [0x01, 0x20, 0, 0, 0, 0, 0, 0] };
        let mut card = Room::new();
        let mut reader = Reader::new(Reading::with(&mut card, Some(LOGIN)));
        let mut nonsense = Nonsense(answers, 0, pmm, Frame::new());
        prop_assert!(meet(&mut reader, &mut [(Technology::F, &mut nonsense)], |_| Harm::None, 200_000));
        prop_assert!(!matches!(reader.dialog().trust(), Trust::Genuine | Trust::LoggedIn));
    }
}
