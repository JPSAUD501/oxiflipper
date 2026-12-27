// SPDX-License-Identifier: GPL-3.0-only

//! What the chat puts on the air, bit by bit, by what the data sheet has a chip do with its registers. One chip was set up
//! by us, and the other by Momentum.

use oxiflipper_cc1101::{
    Airtime, Frequency, LONGEST_PACKET, Packets, Payload, Place, Preset, Radio, Range, Receiving, Rules,
};
use oxiflipper_golden::{Case, open};

use crate::momentum::momentum;
use crate::pretend::{Bench, run};

const RULES: Rules<'static> = Rules { range: Range::Usual, place: Place::Ignored };
const HERTZ: u32 = 433_920_000;

const SYNC1: usize = 0x04;
const PKTLEN: usize = 0x06;
const PKTCTRL0: usize = 0x08;
const FREQ2: usize = 0x0D;
const MDMCFG4: usize = 0x10;
const MDMCFG3: usize = 0x11;
const MDMCFG2: usize = 0x12;
const MDMCFG1: usize = 0x13;
const DEVIATN: usize = 0x15;

/// What has to be the same on both sides, or no bit gets there: the frequency, the rate, the modulation and how far it
/// goes to each side.
type Wave = ([u8; 3], u8, u8, u8, u8);

fn wave(registers: &[u8; 0x2F]) -> Wave {
    let frequency = [registers[FREQ2], registers[FREQ2 + 1], registers[FREQ2 + 2]];
    // The upper half of MDMCFG4 is how wide it listens, and that is of the listener alone.
    (frequency, registers[MDMCFG4] & 0xF, registers[MDMCFG3], registers[MDMCFG2] >> 4 & 0b111, registers[DEVIATN])
}

/// Section 15: a preamble, the sync word, the packet with its length, and a CRC-16 over both.
fn frame(registers: &[u8; 0x2F], packet: &[u8]) -> Vec<u8> {
    assert_eq!(registers[PKTCTRL0] & 0b0111_0111, 0b101, "from the memory, not whitened, with a checksum and a length");
    assert_eq!(registers[MDMCFG2] & 0b1000, 0, "no Manchester");
    assert_eq!(registers[MDMCFG1] & 0x80, 0, "nothing to correct mistakes with");
    let preamble = [2, 3, 4, 6, 8, 12, 16, 24][usize::from(registers[MDMCFG1] >> 4 & 0b111)];
    let words = if registers[MDMCFG2] & 0b11 == 3 { 2 } else { 1 };
    let mut frame = vec![0xAA; preamble];
    for _ in 0..words {
        frame.extend(&registers[SYNC1..SYNC1 + 2]);
    }
    frame.extend(packet);
    frame.extend(checksum(packet).to_be_bytes());
    frame
}

/// Figure 21 of the data sheet: x^16 + x^15 + x^2 + 1, from all ones.
fn checksum(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |sum, byte| {
        (0..8).rev().fold(sum, |sum, bit| {
            let is_one = u16::from(byte >> bit & 1) ^ sum >> 15 == 1;
            sum << 1 ^ if is_one { 0x8005 } else { 0 }
        })
    })
}

/// The text that a chip with these registers takes out of the bits.
fn heard<'f>(registers: &[u8; 0x2F], on: Wave, frame: &'f [u8]) -> Option<&'f [u8]> {
    let (at, sync) = (frame.iter().position(|byte| *byte != 0xAA)?, &registers[SYNC1..SYNC1 + 2]);
    let packet = frame[at..].strip_prefix(sync).filter(|_| wave(registers) == on)?;
    let (packet, sum) = packet.split_at(1 + usize::from(*packet.first()?));
    // Upstream writes a limit of 0, which the data sheet forbids. That it means no limit is assumed.
    let is_short = registers[PKTLEN] == 0 || packet[0] <= registers[PKTLEN];
    (is_short && checksum(packet).to_be_bytes() == *sum).then_some(&packet[1..])
}

fn tuned(bench: &Bench) -> oxiflipper_cc1101::Tuned<Bench, Packets> {
    let radio: Radio<Bench> = bench.radio("inside");
    radio.tune(&Preset::GFSK, Frequency::new(HERTZ).expect("the chip has it")).expect("it tunes")
}

/// Ours sends it, and gives what is on the air.
fn send(text: &[u8]) -> (Wave, Vec<u8>) {
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let payload = Payload::new(text).expect("it fits");
    let mut sending = tuned(&bench).send(&RULES, &airtime, payload).expect("it goes out");
    run(sending.gone()).expect("it is gone");
    let chip = bench.chip();
    (wave(&chip.registers), frame(&chip.registers, &chip.sent[0]))
}

fn with_steps(steps: &str) -> impl Fn(&&Case) -> bool {
    move |case| case.get("place") == "inside" && case.get("steps").contains(steps)
}

#[test]
fn the_bits_of_a_packet_are_the_ones_of_the_settings() {
    let (_, frame) = send(b"Hi");
    // The checksum is from another program.
    assert_eq!(frame, [0xAA, 0xAA, 0xAA, 0xAA, 0x46, 0x4C, 0x02, b'H', b'i', 0x3F, 0x5B]);
}

#[test]
fn momentum_and_this_one_hear_each_other() {
    let golden = open("cc1101/transfers");
    let sends = golden.cases().iter().find(with_steps("preset GFSK idle frequency 433920000 send")).expect("one sends");
    let listens = golden.cases().iter().find(with_steps("preset GFSK idle frequency 433920000 flush-rx rx"));

    let longest = [b'a'; 60];
    for text in [&b"\x1b[0;33mLontra\x1b[0m: ol\xc3\xa1\r\n"[..], &longest] {
        let (on, frame) = send(text);
        assert_eq!(heard(&momentum(listens.expect("one listens")).chip().registers, on, &frame), Some(text));
    }

    let theirs = momentum(sends);
    let theirs = theirs.chip();
    let packet = &theirs.sent[0];
    let (on, frame) = (wave(&theirs.registers), frame(&theirs.registers, packet));
    let bench = Bench::new(None);
    let mut receiving: Receiving<Bench, Packets> = tuned(&bench).receive().expect("it listens");
    let registers = bench.chip().registers;
    let text = heard(&registers, on, &frame).expect("the chip takes it");
    assert_eq!(text, &packet[1..]);
    bench.chip().hear(text, 0, 0x80);
    let mut buffer = [0; LONGEST_PACKET];
    let received = run(receiving.next(&mut buffer)).expect("it came");
    assert_eq!(&buffer[..received.length], text);
    assert_eq!(send(text), (on, frame), "the same text is the same bits");
}
