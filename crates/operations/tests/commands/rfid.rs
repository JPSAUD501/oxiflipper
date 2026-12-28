// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_pretend::{Chip, T5577};
use oxiflipper_rfid::{Card, Protocol, Reader};

use crate::bench::Bench;

const EM4100: [u8; 5] = [0x12, 0x34, 0x56, 0x78, 0x9A];

fn chip_of(card: &Card) -> T5577 {
    let mut blocks = [0; 8];
    let image = card.t5577().expect("a blank can be this card");
    blocks[..image.blocks().len()].copy_from_slice(image.blocks());
    T5577::new(blocks)
}

fn em4100() -> T5577 {
    chip_of(&Card::new(Protocol::Em4100, &EM4100).expect("it is as long"))
}

/// What is near the antenna when somebody types this.
pub fn is_near(bench: &mut Bench, line: &str) {
    let coil = bench.room.device.coil.clone();
    let words: Vec<_> = line.split_ascii_whitespace().collect();
    coil.set_reader(matches!(words[..], ["rfid", "emulate" | "raw_emulate", ..]));
    if line == "rfid raw_emulate /ext/slow.raw\r" {
        coil.be_late_after(100);
    }
    match words[..] {
        ["rfid", "read"] | ["rfid", "read", "normal" | "ask"] => coil.hold(em4100()),
        ["rfid", "write", "AWID", _] => coil.hold(em4100().with_password(7)),
        ["rfid", "write", ..] => coil.hold(T5577::blank()),
        ["rfid", "raw_read", _, "/ext/bad.raw"] => bench.put("bad.raw/file", b""),
        _ => drop(coil.take_away()),
    }
}

/// Pulses come faster than anybody takes them, or a blank is written and read again until it is clear how that went.
pub fn goes_on(bench: &mut Bench, line: &str) {
    if line.contains("slow.raw") {
        bench.wait(600);
        bench.room.device.coil.lose();
    }
    for _ in 0..30 {
        if line.starts_with("rfid write") && !["ritten", ">: "].iter().any(|text| bench.has_said(text)) {
            bench.wait(1_000);
        }
    }
}

fn say(does: &str, card: &Card) -> Vec<String> {
    let bytes: String = card.data().iter().map(|byte| format!("{byte:02x}")).collect();
    vec![format!("{does} {}", card.protocol().name()), format!("tag {bytes}")]
}

/// What a reader hears of what went out last.
fn loaded(bench: &Bench) -> Option<Card> {
    let pulses = bench.room.device.coil.loaded();
    let mut reader = Reader::new(oxiflipper_rfid::Demodulation::Ask);
    pulses.into_iter().find_map(|pulse| reader.feed(pulse))
}

/// What a tag became, or what a reader took the device for, as the recordings say it.
pub fn what_happened(bench: &Bench, line: &str) -> Vec<String> {
    match line.split_ascii_whitespace().collect::<Vec<_>>()[..] {
        ["rfid", "write", name, bytes] => {
            let Some(Chip::T5577(chip)) = bench.room.device.coil.chip() else { return Vec::new() };
            let bytes: Vec<u8> =
                bytes.as_bytes().as_chunks().0.iter().filter_map(|[a, b]| Some(digit(*a)? << 4 | digit(*b)?)).collect();
            let card = Protocol::named(name).and_then(|protocol| Card::new(protocol, &bytes));
            card.filter(|card| chip.blocks() == chip_of(card).blocks()).map_or(Vec::new(), |card| say("write", &card))
        }
        ["rfid", "emulate", _, _] => loaded(bench).map_or(Vec::new(), |card| say("emulate", &card)),
        _ => Vec::new(),
    }
}

fn digit(letter: u8) -> Option<u8> {
    char::from(letter).to_digit(16).map(|digit| digit as u8)
}

#[test]
fn the_waves_of_a_tag_are_kept_and_found_and_go_out_again() {
    let mut bench = Bench::new();
    let coil = bench.room.device.coil.clone();
    coil.hold(em4100());
    bench.send(b"rfid raw_read ask /ext/tag.raw\r");
    bench.wait(1_500);
    bench.send(b"\x03");
    bench.wait(500);
    assert!(!coil.is_energized());
    coil.take_away();
    bench.says();

    bench.send(b"rfid raw_analyze /ext/tag.raw\r");
    bench.wait(5_000);
    let said = bench.says();
    let expected = [
        " <FOUND EM4100>\r\n   Frequency: 125000.000000\r\n  Duty Cycle: 0.500000\r\n       Warns: 0\r\n",
        "    Protocol: EM4100 [12 34 56 78 9A]\r\nFC: 086 Card: 30874 CL:64\n",
    ];
    for part in expected {
        assert!(said.contains(part), "{said}");
    }

    coil.set_reader(true);
    bench.send(b"rfid raw_emulate /ext/tag.raw\r");
    bench.wait(2_000);
    assert_eq!(loaded(&bench).map(|card| card.data().to_vec()), Some(EM4100.to_vec()));
    bench.send(b"\x03");
    bench.wait(1_500);
    assert!(!coil.is_loading());
}

#[test]
fn a_write_waits_for_the_next_blank() {
    let mut bench = Bench::new();
    let coil = bench.room.device.coil.clone();
    bench.send(b"rfid write H10301 010203\r");
    bench.wait(20_000);
    assert!(!bench.says().contains("written"));
    // It has another card, which the command is there to replace.
    coil.hold(em4100());
    bench.wait(30_000);
    let said = bench.says();
    assert!(said.contains("Written!"), "{said}");
    let card = Card::new(Protocol::H10301, &[1, 2, 3]).expect("it is as long");
    let Some(Chip::T5577(chip)) = coil.chip() else { panic!("it was held there") };
    assert_eq!(chip.blocks(), chip_of(&card).blocks());
    assert!(!coil.is_energized());
}
