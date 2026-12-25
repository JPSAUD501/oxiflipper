// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum's driver told the chip, and what ours tells it for the same. The order can be another one, but the chip
//! has to be set the same when it matters, which is when it is told to say something. Each difference is here with its
//! reason.

mod model;

use std::pin::pin;

use model::{Answers, Door, Echo, Said, Script, as_bits, bytes, chip, frame, meet, run, started, world};
use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_nfc::a::{Identity, Uid};
use oxiflipper_nfc::{Checksum, Cycles, Frame, Reader, Receive, Technology};
use oxiflipper_st25r3916::Guise;

/// A register, with what Momentum's driver leaves in it and what ours does. Those of the second space have 40 added.
type Difference = (u8, u8, u8);

/// Momentum leaves the chip to switch the field on after a guard time until it has a field to switch on. That time only
/// counts when the chip looks for other fields first, which neither driver asks for.
const GUARD: Difference = (0x55, 0x33, 0x00);

/// The chip says when no answer came. Momentum has a timer of the processor for that.
const WAITS: [Difference; 2] = [(0x10, 0x00, 0x04), (0x11, 0x00, 0x24)];

/// The chip does not check the checksum. In Momentum it does, and nobody looks at what it says, except for the questions
/// that wake a card of type A, where it does not either.
const RAW: Difference = (0x0A, 0x00, 0x80);

/// Momentum does not set this one for FeliCa. It is what the technology before left there, and all others leave a zero.
const LEFT_OVER: Difference = (0x0D, 0xD8, 0x00);

/// Momentum's driver puts all registers back when it becomes a card of FeliCa, and forgets that it set these when it
/// started: the pins, the coil, how much the field is loaded, and when a field is there. It also forgets what the data
/// sheet wants after that, so that the chip does not turn itself off for being hot too early.
const FORGOTTEN: [Difference; 10] = [
    (0x00, 0x00, 0x07),
    (0x01, 0x00, 0x04),
    (0x26, 0x00, 0x82),
    (0x27, 0x00, 0x82),
    (0x29, 0x70, 0x0F),
    (0x2A, 0x33, 0x11),
    (0x2B, 0x33, 0x00),
    (0x45, 0x00, 0x40),
    (0x68, 0x10, 0x30),
    (0x6A, 0x00, 0x80),
];

/// How much sooner an answer of type A goes out than the chip thinks. A card of FeliCa has none.
const SOONER: Difference = (0x08, 0x29, 0x59);

/// A card of ISO15693 is plain wires, and the chip is one of type A meanwhile. In Momentum it could answer as that one
/// when the wires are not open. The other one is how long nothing is heard after an answer, which has no meaning here.
const NOT_A: [Difference; 2] = [(0x08, 0x50, 0x5D), (0x0F, 0x08, 0x02)];

/// How far the pulses that Momentum plays can be off, in ticks of a clock of 64 MHz. Each of its pulses is a whole
/// number of them, and it only makes up for that while it plays, which is not in the recording.
const ROUNDED: f64 = 16.0;

fn golden() -> Golden {
    open("nfc-chip/transfers")
}

fn case<'a>(golden: &'a Golden, name: &str) -> &'a Case {
    golden.cases().iter().find(|case| case.name() == name).unwrap_or_else(|| panic!("there is no case {name}"))
}

/// Tells a chip all that Momentum told it, from the start on.
fn replay(name: &str) -> Door {
    let golden = golden();
    let world = world();
    let (door, other) = (chip(&world), chip(&world));
    if name.contains("card of") {
        other.with(|reader| {
            reader.registers[2] = 0x88;
            reader.is_running = true;
        });
    }
    let start = (!name.starts_with("start")).then_some("start");
    for name in start.into_iter().chain([name]) {
        let case = case(&golden, name);
        door.with(|chip| chip.supply = case.get("supply").parse().expect("a number"));
        for told in case.all("spi").filter(|told| !told.contains(" gives ")) {
            world.borrow_mut().transfer(door.who, &bytes(told), &mut []);
            world.borrow_mut().settle();
        }
    }
    door
}

/// Which registers are not the same. What the chip itself writes is left out, and so are the masks of the interrupts:
/// each driver waits for others.
fn differences(theirs: &[u8; 128], ours: &[u8; 128]) -> Vec<Difference> {
    (0..128)
        .filter(|at| !(0x16..=0x20).contains(at) && theirs[*at] != ours[*at])
        .map(|at| (at as u8, theirs[at], ours[at]))
        .collect()
}

fn last_said(door: &Door) -> Said {
    door.with(|chip| chip.said.last().cloned().expect("it said something"))
}

fn compare(name: &str, theirs: &Said, ours: &Said, expected: &[Difference]) {
    let what = |said: &Said| (said.command, said.fifo.clone(), said.bits);
    assert_eq!(what(theirs), what(ours), "{name}");
    assert_eq!(theirs.memory, ours.memory, "{name}");
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    let found = differences(&theirs.registers, &ours.registers);
    assert_eq!(found, expected, "{name}: {found:02X?}");
}

#[test]
fn the_chip_starts_the_same() {
    for name in ["start", "start on a low battery", "start on 3.6 V"] {
        let theirs = replay(name);
        let world = world();
        let ours = chip(&world);
        ours.with(|chip| chip.supply = theirs.with(|chip| chip.supply));
        started(&ours);
        let read = |door: &Door| door.with(|chip| (chip.registers, chip.allows_heat));
        let ((theirs, their_heat), (ours, our_heat)) = (read(&theirs), read(&ours));
        assert_eq!(differences(&theirs, &ours), [GUARD], "{name}");
        assert!(their_heat && our_heat);
    }
}

#[test]
fn a_reader_sets_the_chip_the_same() {
    use Technology::{A, B, F, V};
    let long = "5A".repeat(256);
    let longest_v = "1B".repeat(31);
    for (name, technology, question, others) in [
        ("a reader of type A wakes a card", A, Frame::short(0x52, 7), &[][..]),
        ("a reader of type A wakes a new card", A, Frame::short(0x26, 7), &[]),
        ("a reader of type A asks", A, frame("3000"), &[RAW]),
        ("a reader of type A asks a lot", A, frame(&long), &[RAW]),
        // The bytes C0, 00, 51 and 80, each with the bit after it.
        ("a reader of type A with a parity of its own", A, Frame::from_stream(&bytes("C000014702"), 36), &[RAW]),
        ("a reader of type B asks", B, frame("050008"), &[RAW]),
        ("a reader of FeliCa asks", F, frame("0600FFFF0000"), &[RAW, LEFT_OVER]),
        ("a reader of ISO15693 asks", V, frame("260100F60A"), &[RAW]),
        ("a reader of ISO15693 asks 31 bytes", V, frame(&longest_v), &[RAW]),
    ] {
        let theirs = last_said(&replay(name));
        let world = world();
        let ours = chip(&world);
        let receive = if question.has_own_parity() { Receive::Kept } else { Receive::Checked };
        read(&ours, &mut Script::new(technology, []).then(receive, question));
        compare(name, &theirs, &last_said(&ours), &[others, &WAITS].concat());
    }
}

fn read(door: &Door, reader: &mut dyn Reader) {
    run(&door.world, pin!(started(door).reading().talk(reader)), &mut []).expect("it goes on to the end");
}

const FOUR: Guise = Guise::A(Identity { uid: Uid::Four([0xDE, 0xAD, 0xBE, 0xEF]), atqa: [0, 4], sak: 8 });
const FELICA: Guise =
    Guise::F { system: [0x12, 0xFC], number: [1, 2, 3, 4, 5, 6, 7, 8], abilities: [17, 18, 19, 20, 21, 22, 23, 24] };

/// The questions that choose a card, and one more.
fn choose(parts: &[&str], last: &str) -> Vec<Frame> {
    let wake = Frame::short(0x52, 7);
    let parts = parts.iter().zip([0x93, 0x95]).map(|(part, level)| {
        let mut question = frame(&format!("{level:02X}70{part}"));
        question.push_checksum(Checksum::A);
        question
    });
    [wake].into_iter().chain(parts).chain([frame(last)]).collect()
}

#[test]
fn a_card_sets_the_chip_the_same() {
    let seven = Identity { uid: Uid::Seven([4, 0x11, 0x22, 0x33, 0x44, 0x55, 0x80]), atqa: [0, 0x44], sak: 0x20 };
    let own = "a card of type A with a parity of its own";
    let mut encrypted = Frame::new();
    for (at, byte) in bytes("0123456789").into_iter().enumerate() {
        encrypted.push_with_parity(byte, 0x15 >> at & 1 != 0);
    }
    let felica = [&FORGOTTEN[..], &[SOONER]].concat();
    let choose_four = |last| choose(&["DEADBEEF22"], last);
    for (name, guise, technology, questions, answer, others) in [
        ("a card of type A with 4 bytes", FOUR, Technology::A, choose_four("3000"), frame("0102"), &[][..]),
        (
            "a card of type A with 7 bytes",
            Guise::A(seven),
            Technology::A,
            choose(&["88041122BF", "33445580A2"], "E080"),
            frame("0578"),
            &[],
        ),
        ("a card of type A answers a few bits", FOUR, Technology::A, choose_four("3000"), Frame::short(0x0A, 4), &[]),
        (own, FOUR, Technology::A, choose_four("3000"), encrypted, &[]),
        ("a card of FeliCa", FELICA, Technology::F, vec![frame("1006")], frame("0C07"), &felica[..]),
        ("a card of ISO15693", Guise::V, Technology::V, vec![frame("26011B")], frame("0001E4"), &NOT_A),
        ("a card of ISO15693 answers with a start", Guise::V, Technology::V, vec![Frame::new()], Frame::new(), &NOT_A),
    ] {
        let golden = golden();
        let theirs = last_said(&replay(name));
        let world = world();
        let (reader_door, card_door) = (chip(&world), chip(&world));
        let mut card = Answers::new(Cycles(1236), [answer]);
        let mut reader = Script::new(technology, questions);
        meet((&reader_door, &mut reader), (&card_door, &guise, &mut card));
        assert!(card_door.with(|chip| chip.allows_heat));

        let command = theirs.command;
        let all = card_door.with(|chip| std::mem::take(&mut chip.said));
        let ours = all.iter().rev().find(|said| said.command == command).expect("it said that");
        let mut theirs = theirs;
        if name == own {
            // Nobody told the chip who it is in this one.
            theirs.memory = ours.memory;
        }
        compare(name, &theirs, ours, &[others, &[GUARD]].concat());

        if let Some(ticks) = case(&golden, name).find("ticks") {
            let theirs = edges(&oxiflipper_golden::unpack_pulses(ticks));
            let ours: Vec<f64> =
                world.borrow().played[0].edges.iter().map(|edge| f64::from(*edge) * 64.0 / 13.56).collect();
            assert_eq!(theirs.len(), ours.len(), "{name}");
            let worst = theirs.iter().zip(&ours).map(|(theirs, ours)| (theirs - ours).abs()).fold(0.0, f64::max);
            assert!(worst < ROUNDED, "{name}: {worst}");
        }
    }
}

/// When the line changes, counted from the first time that it is high.
fn edges(pulses: &[i32]) -> Vec<f64> {
    let mut edges = Vec::new();
    let mut now = 0;
    let mut is_high = false;
    for pulse in pulses.iter().skip_while(|pulse| **pulse < 0) {
        if (*pulse > 0) != is_high {
            edges.push(f64::from(now));
            is_high = !is_high;
        }
        now += pulse.abs();
    }
    if is_high {
        edges.push(f64::from(now));
    }
    edges
}

#[test]
fn a_reader_of_iso15693_hears_the_same() {
    let golden = golden();
    let mut count = 0;
    for case in golden.cases().iter().filter(|case| case.name().starts_with("a reader of ISO15693 hears")) {
        count += 1;
        let halves = case.all("do").find_map(|step| step.strip_prefix("hear=")).expect("it hears");
        let world = world();
        let door = chip(&world);
        let loads = as_bits(&bytes(halves));
        world.borrow_mut().echoes.push_back(Echo { technology: Technology::V, after: 4352, loads });
        let mut reader = Script::new(Technology::V, [frame("2601")]);
        read(&door, &mut reader);
        let theirs = match case.name() {
            // Momentum has an error of its own for this one, with which its poller knows that a card did what it was
            // told. For us it is a frame with nothing in it.
            "a reader of ISO15693 hears only the start of one" => "/0",
            _ => case.find("heard").unwrap_or("broken"),
        };
        assert_eq!(reader.heard, [theirs], "{}", case.name());
    }
    assert_eq!(count, 5);
}
