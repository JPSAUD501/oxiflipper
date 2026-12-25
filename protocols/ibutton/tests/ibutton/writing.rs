// SPDX-License-Identifier: GPL-3.0-only

//! What is done to a blank, against the steps in upstream's `lib/ibutton/protocols/blanks`.

use oxiflipper_ibutton::{Act, Answer, Blank, Model, Op, Rom, Speed, Writing, Written};

use crate::bus::{script, silence};

/// In binary, no byte of it reads the same in both directions, and none is the opposite of another one.
const ROM: Rom = Rom([0x01, 0x23, 0x45, 0x67, 0x80, 0x0B, 0x2D, 0x4F]);

/// Says this number when it is asked for it, and only ones before that.
fn saying(rom: Rom) -> impl FnMut(Op) -> Answer {
    let mut at = usize::MAX;
    move |op| match op.act {
        Act::Write(0x33) => {
            at = 0;
            Answer::Nothing
        }
        Act::Read if at < 8 => {
            at += 1;
            Answer::Byte(rom.0[at - 1])
        }
        _ => silence(op),
    }
}

fn steps(speed: Speed, steps: impl IntoIterator<Item = (Act, u32)>) -> Vec<Op> {
    steps.into_iter().map(|(act, pause)| Op { act, speed, pause }).collect()
}

fn bits(rom: Rom, turned: bool, after_byte: u32) -> impl Iterator<Item = (Act, u32)> {
    (0..64).map(move |at| {
        let bit = rom.0[at / 8] >> (at % 8) & 1 == 1;
        (Act::WriteBit(bit != turned), 5_000 + if at % 8 == 7 { after_byte } else { 0 })
    })
}

fn read_back() -> impl Iterator<Item = (Act, u32)> {
    [(Act::Reset, 0), (Act::Write(0x33), 0)].into_iter().chain([(Act::Read, 0); 8])
}

#[test]
fn a_rw1990_is_written_as_upstream_does() {
    // `rw1990_write_v1` and `rw1990_write_v2`: only the flag and which way round its bits are differ.
    for (blank, flag, turned) in [(Blank::Rw1990_1, 0xD1, true), (Blank::Rw1990_2, 0x1D, false)] {
        let blanks: &[Blank] = if turned { &[Blank::Rw1990_1] } else { &[Blank::Rw1990_2] };
        let (ops, written) = script(&mut Writing::new(ROM, blanks), saying(ROM));
        let open = [(Act::Reset, 0), (Act::Write(flag), 10), (Act::WriteBit(!turned), 5_000)];
        let close = [(Act::Write(flag), 0), (Act::WriteBit(turned), 10_000)];
        let expected = open
            .into_iter()
            .chain([(Act::Reset, 0), (Act::Write(0xD5), 0)])
            .chain(bits(ROM, turned, 30_000))
            .chain(close)
            .chain(read_back());
        assert_eq!(ops, steps(Speed::Regular, expected));
        assert_eq!(written, Written::As(blank));
    }
}

#[test]
fn a_tm01x_is_written_as_upstream_does() {
    let (ops, written) = script(&mut Writing::new(ROM, &[Blank::Tm01x]), saying(ROM));
    let start =
        [(Act::Reset, 0), (Act::Write(0xC1), 10), (Act::WriteBit(true), 5_000), (Act::Reset, 0), (Act::Write(0xC5), 0)];
    assert_eq!(ops, steps(Speed::Tm01x, start.into_iter().chain(bits(ROM, false, 0)).chain(read_back())));
    assert_eq!(written, Written::As(Blank::Tm01x));
}

#[test]
fn a_tm2004_is_written_as_upstream_does_and_then_read_back_whole() {
    let mut reads = 0;
    let mut last = saying(ROM);
    let (ops, written) = script(&mut Writing::new(ROM, &[Blank::Tm2004]), |op| match op.act {
        // A check that nobody knows how to work out, and then the byte itself.
        Act::Read if reads < 16 => {
            reads += 1;
            Answer::Byte(if reads % 2 == 1 { 0xEE } else { ROM.0[reads / 2 - 1] })
        }
        _ => last(op),
    });
    let start = [(Act::Reset, 0), (Act::Write(0x3C), 0), (Act::Write(0), 0), (Act::Write(0), 0)];
    let bytes = ROM
        .0
        .into_iter()
        .flat_map(|byte| [(Act::Write(byte), 0), (Act::Read, 600), (Act::WriteBit(true), 50_000), (Act::Read, 0)]);
    assert_eq!(ops, steps(Speed::Regular, start.into_iter().chain(bytes).chain(read_back())));
    assert_eq!(written, Written::As(Blank::Tm2004));
}

/// The order is that of `dallas_ds1990_write_id`.
#[test]
fn a_blank_that_takes_nothing_is_tried_in_every_way() {
    let before = Rom([0xFF, 0, 0, 0, 0, 0, 0, 0]);
    let (ops, written) = script(&mut Writing::new(ROM, Model::Ds1990.blanks()), saying(before));
    assert_eq!(written, Written::Refused(before));
    let commands = ops.windows(2).filter_map(|ops| match (ops[0].act, ops[1].act) {
        (Act::Reset, Act::Write(command)) => Some(command),
        _ => None,
    });
    // The TM2004 stops at the first byte that is not there.
    assert_eq!(commands.collect::<Vec<_>>(), [0xD1, 0xD5, 0x33, 0x1D, 0xD5, 0x33, 0x3C, 0x33, 0xC1, 0xC5, 0x33]);
}

#[test]
fn a_blank_that_is_not_there_is_not_waited_for() {
    let nobody = |op: Op| if op.act == Act::Reset { Answer::Present(false) } else { silence(op) };
    let (ops, written) = script(&mut Writing::new(ROM, Model::Ds1990.blanks()), nobody);
    assert_eq!((ops.len(), written), (1, Written::Gone));
}
