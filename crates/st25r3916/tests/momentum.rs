// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum's driver told the chip, and what ours tells it for the same. The order can be another one, but the chip
//! has to be set the same when it matters, which is when it is told to say something. Each difference is here with its
//! reason.

mod model;

use std::pin::pin;

use model::{
    Answers, Door, Echo, Said, Script, as_bits, beside, bytes, chip, frame, meet, pass, run, started, text, world,
};
use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_nfc::a::{self, Identity, Uid};
use oxiflipper_nfc::frame::LONGEST_STREAM;
use oxiflipper_nfc::{Card, Checksum, Cycles, Frame, Receive, Technology};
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

/// Several cards can answer a question for the number, and the data sheet wants this for that one. Momentum has no way to
/// tell them apart, and leaves it off.
const SEVERAL: Difference = (0x05, 0x00, 0x01);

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

/// An answer that is no whole byte has no parity. So the chip can send it, and this is how many bits it has. Momentum
/// plays it itself when the reader encrypts.
const FEW_BITS: Difference = (0x23, 0x00, 0x04);

/// What a reader leaves behind. Momentum puts some of the settings back to those that the chip starts with. Nothing uses
/// them while the chip rests, and the next job of ours sets all of them.
const READER_DONE: [Difference; 6] =
    [RAW, (0x0B, 0x00, 0x08), (0x0C, 0x2C, 0x2D), (0x4C, 0x93, 0x51), WAITS[0], WAITS[1]];

/// The same for a card that no reader came to. Ours tells the chip what to answer by itself when a field comes, and the
/// last one is how the chip counts until then, when it only knows the long steps.
const CARD_DONE: [Difference; 7] = [
    GUARD,
    (0x03, 0x08, 0x88),
    (0x0B, 0x00, 0x08),
    (0x0C, 0x2C, 0x2D),
    (0x4C, 0x93, 0x51),
    (0x08, 0x5C, 0x50),
    (0x12, 0x00, 0x08),
];

/// How far the pulses that Momentum plays can be off, in ticks of a clock of 64 MHz. Each of its pulses is a whole
/// number of them, and it only makes up for that while it plays, which is not in the recording.
const ROUNDED: f64 = 16.0;

fn golden() -> Golden {
    open("nfc-chip/transfers")
}

/// The cases of one kind. Each kind has a test that goes through all of them, so none is recorded and then compared with
/// nothing.
fn cases<'a>(golden: &'a Golden, kind: &'a str) -> impl Iterator<Item = &'a Case> {
    let is_known = |case: &Case| ["start", "a reader", "a card", "a field"].iter().any(|kind| is_of(case, kind));
    assert!(golden.cases().iter().all(is_known), "a case is of no kind");
    golden.cases().iter().filter(move |case| is_of(case, kind))
}

fn is_of(case: &Case, kind: &str) -> bool {
    case.name().starts_with(kind)
}

/// What comes after the name of a step.
fn step<'a>(case: &'a Case, name: &str) -> Option<&'a str> {
    case.all("do").filter_map(|step| step.split_once('=')).find(|(other, _)| *other == name).map(|(_, what)| what)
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
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it is one of them");
        door.with(|chip| chip.supply = case.get("supply").parse().expect("a number"));
        for told in case.all("spi").filter(|told| !told.contains(" gives ")) {
            world.borrow_mut().transfer(door.who, &bytes(told), &mut []);
            world.borrow_mut().settle();
        }
    }
    door
}

fn registers(door: &Door) -> [u8; 128] {
    door.with(|chip| chip.registers)
}

fn all_said(door: &Door) -> Vec<Said> {
    door.with(|chip| std::mem::take(&mut chip.said))
}

/// What the chip itself writes is left out, and so are the masks of the interrupts: each driver waits for others.
fn compare_registers(name: &str, theirs: &[u8; 128], ours: &[u8; 128], expected: &[Difference]) {
    let found: Vec<Difference> = (0..128)
        .filter(|at| !(0x16..=0x20).contains(at) && theirs[*at] != ours[*at])
        .map(|at| (at as u8, theirs[at], ours[at]))
        .collect();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(found, expected, "{name}: {found:02X?}");
}

fn compare(name: &str, theirs: &Said, ours: &Said, expected: &[Difference]) {
    let what = |said: &Said| (said.command, said.fifo.clone(), said.bits);
    assert_eq!(what(theirs), what(ours), "{name}");
    assert_eq!(theirs.memory, ours.memory, "{name}");
    compare_registers(name, &theirs.registers, &ours.registers, expected);
}

#[test]
fn the_chip_starts_the_same() {
    for case in cases(&golden(), "start") {
        let theirs = replay(case.name());
        let world = world();
        let ours = chip(&world);
        ours.with(|chip| chip.supply = theirs.with(|chip| chip.supply));
        started(&ours);
        compare_registers(case.name(), &registers(&theirs), &registers(&ours), &[GUARD]);
        assert!(theirs.with(|chip| chip.allows_heat) && ours.with(|chip| chip.allows_heat));
    }
}

/// A question of a case, as our readers ask it, and what the chip hears then.
struct Exchange<'a> {
    technology: Technology,
    question: Frame,
    receive: Receive,
    answer: Option<&'a str>,
}

impl Exchange<'_> {
    fn all_of(case: &Case) -> Vec<Exchange<'_>> {
        let mut technology = Technology::A;
        let mut all: Vec<Exchange<'_>> = Vec::new();
        for step in case.all("do") {
            let (name, what) = step.split_once('=').unwrap_or((step, ""));
            let (question, receive) = match name {
                // As `a::Choosing` asks these three.
                "wupa" => (Frame::short(0x52, 7), Receive::Collisions),
                "reqa" => (Frame::short(0x26, 7), Receive::Collisions),
                "ask-number" => (frame(what), Receive::Collisions),
                "ask" => (frame(what), Receive::Checked),
                "ask-own" => (part(what, Receive::Kept), Receive::Kept),
                "hear" => {
                    all.last_mut().expect("it asked before").answer = Some(what);
                    continue;
                }
                "reader" => {
                    technology = match what {
                        "a" => Technology::A,
                        "b" => Technology::B,
                        "f" => Technology::F,
                        "v" => Technology::V,
                        _ => panic!("there is no technology {what}"),
                    };
                    continue;
                }
                "wake" | "field" | "reset" | "rest" => continue,
                _ => panic!("nobody compares {step}"),
            };
            all.push(Exchange { technology, question, receive, answer: None });
        }
        all
    }

    fn differences(&self) -> Vec<Difference> {
        let mut all = WAITS.to_vec();
        if self.question.bits() != 7 {
            all.push(RAW);
            all.extend((self.receive == Receive::Collisions).then_some(SEVERAL));
        }
        all.extend((self.technology == Technology::F).then_some(LEFT_OVER));
        all
    }

    fn echo(&self) -> Option<Echo> {
        let answer = self.answer?;
        let loads = match self.technology {
            Technology::A => {
                let mut stream = [0; LONGEST_STREAM];
                let length = part(answer, self.receive).to_stream(&mut stream);
                halves(&as_bits(&stream)[..length])
            }
            Technology::B | Technology::F | Technology::V => as_bits(&bytes(answer)),
        };
        Some(Echo { technology: self.technology, after: 4352, loads })
    }
}

/// `BYTES` or `BYTES/BITS`, with a parity bit after each byte when it is kept.
fn part(what: &str, receive: Receive) -> Frame {
    let (hex, bits) = what.split_once('/').unwrap_or((what, ""));
    let bytes = bytes(hex);
    let bits = bits.parse().unwrap_or(bytes.len() * 8);
    if receive == Receive::Kept {
        return Frame::from_stream(&bytes, bits);
    }
    let mut frame = Frame::new();
    as_bits(&bytes)[..bits].iter().for_each(|bit| frame.push_bit(*bit));
    frame
}

/// How a card of type A loads the field: a one to start, and each bit in the first or the second half of its time.
fn halves(bits: &[bool]) -> Vec<bool> {
    [true].iter().chain(bits).flat_map(|bit| [*bit, !*bit]).collect()
}

#[test]
fn a_reader_sets_the_chip_and_hears_the_same() {
    for case in cases(&golden(), "a reader") {
        let name = case.name();
        let world = world();
        let ours = chip(&world);
        let mut radio = started(&ours);
        let mut reading = radio.reading();
        let exchanges = Exchange::all_of(case);
        for exchange in &exchanges {
            world.borrow_mut().echoes.extend(exchange.echo());
            let mut reader = Script::new(exchange.technology, []).then(exchange.receive, exchange.question.clone());
            run(&world, pin!(reading.talk(&mut reader)), &mut []).expect("it goes on to the end");
            let expected = match (exchange.answer, case.find("heard"), case.find("error")) {
                (None, ..) => "silence".to_owned(),
                (_, Some(heard), _) => text(&part(heard, exchange.receive)),
                // Momentum has an error of its own for only the start of an answer, with which its poller knows that a
                // card did what it was told. For us it is a frame with nothing in it.
                (.., Some("6")) => "/0".to_owned(),
                _ => "broken".to_owned(),
            };
            assert_eq!(reader.heard, [expected], "{name}");
        }
        drop(reading);

        let theirs = replay(name);
        let (their_said, our_said) = (all_said(&theirs), all_said(&ours));
        assert_eq!([their_said.len(), our_said.len()], [exchanges.len(); 2], "{name}");
        for ((theirs, ours), exchange) in their_said.iter().zip(&our_said).zip(&exchanges) {
            compare(name, theirs, ours, &exchange.differences());
        }
        if case.all("do").any(|step| step == "rest") {
            compare_registers(name, &registers(&theirs), &registers(&ours), &READER_DONE);
        }
    }
}

const FOUR: Identity = Identity { uid: Uid::Four([0xDE, 0xAD, 0xBE, 0xEF]), atqa: [0, 4], sak: 8 };
const SEVEN: Identity =
    Identity { uid: Uid::Seven([4, 0x11, 0x22, 0x33, 0x44, 0x55, 0x80]), atqa: [0, 0x44], sak: 0x20 };
const FELICA: Guise =
    Guise::F { system: [0x12, 0xFC], number: [1, 2, 3, 4, 5, 6, 7, 8], abilities: [17, 18, 19, 20, 21, 22, 23, 24] };

/// The questions that choose a card, and one more.
fn choose(identity: Identity, last: Frame) -> Vec<Frame> {
    let parts: &[&str] = match identity.uid {
        Uid::Four(_) => &["9370DEADBEEF22"],
        _ => &["937088041122BF", "957033445580A2"],
    };
    let wake = Frame::short(0x52, 7);
    [wake].into_iter().chain(parts.iter().map(|part| with_checksum(part))).chain([last]).collect()
}

fn with_checksum(hex: &str) -> Frame {
    let mut frame = frame(hex);
    frame.push_checksum(Checksum::A);
    frame
}

/// The cards of which the chip knows the coding.
#[test]
fn a_card_sets_the_chip_the_same() {
    let mut encrypted = Frame::new();
    for (at, byte) in bytes("0123456789").into_iter().enumerate() {
        encrypted.push_with_parity(byte, 0x15 >> at & 1 != 0);
    }
    let answers = |answer: Frame| -> Box<dyn Card> { Box::new(Answers::new(Cycles(1236), [answer])) };
    let only_a_number = || -> Box<dyn Card> { Box::new(a::Chip::new(FOUR, ())) };
    for case in cases(&golden(), "a card").filter(|case| !is_of(case, "a card of ISO15693")) {
        let name = case.name();
        let few_bits = "a card of type A answers a few bits by itself";
        let (guise, last, mut card) = match name {
            "a card of type A with 4 bytes" => (Guise::A(FOUR), frame("3000"), answers(frame("0102"))),
            "a card of type A with 7 bytes" => (Guise::A(SEVEN), frame("E080"), answers(frame("0578"))),
            "a card of type A answers a few bits" => (Guise::A(FOUR), frame("3000"), answers(Frame::short(0x0A, 4))),
            _ if name == few_bits => (Guise::A(FOUR), frame("3000"), answers(Frame::short(0x0A, 4))),
            "a card of type A with a parity of its own" => (Guise::A(FOUR), frame("3000"), answers(encrypted.clone())),
            "a card of type A sleeps" => (Guise::A(FOUR), with_checksum("5000"), only_a_number()),
            "a card of type A is idle" => (Guise::A(FOUR), Frame::short(0x52, 7), only_a_number()),
            "a card of FeliCa" => (FELICA, frame("1006"), answers(frame("0C07"))),
            "a card is done" => {
                let door = chip(&world());
                beside((&door, &Guise::A(FOUR), &mut *only_a_number()), pass(&door, Cycles::millis(20)));
                compare_registers(name, &registers(&replay(name)), &registers(&door), &CARD_DONE);
                continue;
            }
            _ => panic!("nobody compares {name}"),
        };
        let (technology, questions, others) = match guise {
            Guise::A(identity) => (Technology::A, choose(identity, last), vec![GUARD]),
            _ => (Technology::F, vec![last], [&FORGOTTEN[..], &[SOONER, GUARD]].concat()),
        };
        let world = world();
        let (reader_door, card_door) = (chip(&world), chip(&world));
        meet((&reader_door, &mut Script::new(technology, questions)), (&card_door, &guise, &mut *card));
        assert!(card_door.with(|chip| chip.allows_heat));

        // Once when it starts to wait for a reader, and once for what this case is about.
        let (theirs, ours) = (all_said(&replay(name)), all_said(&card_door));
        let ([_, theirs], [_, ours]) = (&theirs[..], &ours[..]) else { panic!("{name}: {theirs:02X?} {ours:02X?}") };
        // In some cases nobody told the chip who it is.
        let memory = if step(case, "be-a").or(step(case, "be-f")).is_some() { theirs.memory } else { ours.memory };
        let theirs = Said { memory, ..theirs.clone() };
        let Some(ticks) = case.find("ticks") else {
            compare(name, &theirs, ours, &others);
            continue;
        };
        if name == few_bits {
            compare_registers(name, &theirs.registers, &ours.registers, &[GUARD, FEW_BITS]);
            let half = 64.0 * 64.0 / 13.56;
            let loads: Vec<bool> =
                (0..10).map(|at| edges(ticks).iter().any(|edge| ((edge + ROUNDED) / half) as usize == at)).collect();
            assert_eq!(loads, halves(&as_bits(&ours.fifo)[..ours.bits]), "{name}");
        } else {
            compare(name, &theirs, ours, &others);
            compare_pulses(name, ticks, &card_door);
        }
    }
}

/// The reader makes the pauses of the recording, so this is also what a card makes of them.
#[test]
fn a_card_of_iso15693_hears_and_answers_the_same() {
    for case in cases(&golden(), "a card of ISO15693") {
        let name = case.name();
        let pauses = as_bits(&bytes(step(case, "hear").expect("it hears")));
        let is_start = case.all("do").any(|step| step == "start-only");
        let answer = step(case, "answer").map(frame).or(is_start.then(Frame::new));
        let world = world();
        let (reader_door, card_door) = (chip(&world), chip(&world));
        let mut card = Answers::new(Cycles(4352), answer);
        let mut other = started(&reader_door);
        let talking = async {
            // It turns the field on, and says nothing that this card knows.
            let mut reading = other.reading();
            let mut wake = Script::new(Technology::A, [Frame::short(0x52, 7)]);
            reading.talk(&mut wake).await.expect("the field is on");
            let start = world.borrow().now + 1000;
            let places = (0..).zip(&pauses).filter(|(_, is_pause)| **is_pause).map(|(place, _)| start + place * 128);
            world.borrow_mut().pause_at(places);
            pass(&reader_door, Cycles::millis(40)).await;
        };
        beside((&card_door, &Guise::V, &mut card), talking);

        let heard = match name {
            // Momentum loses its place here after the first silence. The standard has both codings.
            "a card of ISO15693 hears 1 and 1, one of 256" => ("nothing", "0101/16"),
            "a card of ISO15693 hears 38 and 1, one of 256" => ("nothing", "2601/16"),
            _ => (case.get("heard"), case.get("heard")),
        };
        assert_eq!((case.get("heard"), card.heard.join(" ").as_str()), heard, "{name}");
        let (theirs, ours) = (all_said(&replay(name)), all_said(&card_door));
        let (theirs, ours) = (theirs.last().expect("it listens"), ours.last().expect("it listens"));
        compare(name, theirs, ours, &[&NOT_A[..], &[GUARD]].concat());
        if let Some(ticks) = case.find("ticks") {
            compare_pulses(name, ticks, &card_door);
        }
    }
}

fn compare_pulses(name: &str, ticks: &str, door: &Door) {
    let theirs = edges(ticks);
    let ours: Vec<f64> =
        door.world.borrow().played[0].edges.iter().map(|edge| f64::from(*edge) * 64.0 / 13.56).collect();
    assert_eq!(theirs.len(), ours.len(), "{name}");
    let worst = theirs.iter().zip(&ours).map(|(theirs, ours)| (theirs - ours).abs()).fold(0.0, f64::max);
    assert!(worst < ROUNDED, "{name}: {worst}");
}

/// When the line changes, counted from the first time that it is high.
fn edges(ticks: &str) -> Vec<f64> {
    let pulses = oxiflipper_golden::unpack_pulses(ticks);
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
fn the_field_of_somebody_else_is_looked_for_the_same() {
    for case in cases(&golden(), "a field") {
        let world = world();
        let door = chip(&world);
        let mut radio = started(&door);
        let watching = run(&world, pin!(radio.watch()), &mut []).expect("it watches");
        let during = registers(&door);
        drop(watching);
        let is_over = case.all("do").any(|step| step == "unwatch");
        let ours = if is_over { registers(&door) } else { during };
        compare_registers(case.name(), &registers(&replay(case.name())), &ours, &[GUARD]);
    }
}
