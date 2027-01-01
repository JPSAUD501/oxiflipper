// SPDX-License-Identifier: GPL-3.0-only

//! The answers that a card has ready, and which one of them a reader gets.

use oxiflipper_nfc::{Blocks, Card, Checksum, Frame, Front, NoRoom, Prepared, Reply};

fn frame(bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    frame.extend(bytes);
    frame
}

fn says(card: &mut Prepared, asked: &[u8]) -> Option<Frame> {
    match card.heard(&frame(asked)) {
        Reply::Send { frame, .. } => Some(frame.clone()),
        Reply::Silence | Reply::Sleep => None,
    }
}

#[test]
fn the_longest_start_that_fits_has_the_answer() {
    let mut card = Prepared::new(Front::V);
    assert_eq!(says(&mut card, &[2, 0x20, 1]), None);
    // Bits after the last whole byte, and a parity of its own, are part of an answer.
    let mut odd = Frame::new();
    odd.push_with_parity(0x01, true);
    odd.push_with_parity(0x01, false);
    let short = Frame::short(0x0A, 4);
    for (start, answer) in [(&[2, 0x20][..], &odd), (&[2, 0x20, 1], &short), (&[], &frame(&[9; 200]))] {
        assert_eq!(card.prepare(start, Some(answer)), Ok(()));
    }
    let asked: [&[u8]; 4] = [&[2, 0x20, 1, 5], &[2, 0x20, 2], &[2, 0x21], &[]];
    let answers = asked.map(|asked| says(&mut card, asked));
    assert_eq!(answers, [Some(short), Some(odd.clone()), Some(frame(&[9; 200])), Some(frame(&[9; 200]))]);

    assert_eq!(card.prepare(&[2, 0x20, 1], None), Ok(()));
    assert_eq!(says(&mut card, &[2, 0x20, 1, 5]), Some(odd));
    assert_eq!(card.prepare(&[2, 0x20], Some(&frame(&[7]))), Ok(()));
    assert_eq!(says(&mut card, &[2, 0x20, 1, 5]), Some(frame(&[7])));

    // The end of a frame alone is a question in ISO15693, and the start of one alone is an answer.
    assert_eq!(card.prepare(&[], Some(&Frame::new())), Ok(()));
    assert_eq!(says(&mut card, &[]), Some(Frame::new()));
}

#[test]
fn an_answer_without_room_leaves_the_others_as_they_are() {
    let mut card = Prepared::new(Front::V);
    let most = (0..=u8::MAX).take_while(|at| card.prepare(&[*at], Some(&frame(&[*at; 100]))).is_ok()).count() as u8;
    assert!((5..12).contains(&most), "{most}");
    assert_eq!(card.prepare(&[0], Some(&frame(&[1; 250]))), Err(NoRoom));
    for at in 0..most {
        assert_eq!(says(&mut card, &[at]), Some(frame(&[at; 100])));
    }
    // One of the same size takes the place of another, also when all is full.
    assert_eq!(card.prepare(&[0], Some(&frame(&[1; 100]))), Ok(()));
    assert_eq!(says(&mut card, &[0]), Some(frame(&[1; 100])));
}

#[test]
fn of_the_answers_for_once_the_last_ones_stay() {
    let mut card = Prepared::new(Front::V);
    assert_eq!(card.prepare(&[], Some(&frame(&[0]))), Ok(()));
    for at in 1..=5 {
        assert_eq!(card.prepare_once(&[at], &frame(&[at; 200])), Ok(()));
    }
    assert_eq!(says(&mut card, &[1]), Some(frame(&[0])));
    for at in 2..=5 {
        let answers = [says(&mut card, &[at]), says(&mut card, &[at])];
        assert_eq!(answers, [Some(frame(&[at; 200])), Some(frame(&[0]))]);
    }
}

#[test]
fn a_memory_is_answered_block_by_block() {
    let mut card = Prepared::new(Front::V);
    let whole = |bytes: &[u8]| {
        let mut frame = frame(bytes);
        frame.push_checksum(Checksum::B);
        frame
    };
    let blocks = Blocks { start: &[2, 0x20], first: 0, head: &[0], size: 2, memory: &[1, 2, 3, 4, 5, 6] };
    assert_eq!(card.prepare_blocks(Blocks { size: 4, ..blocks }), Err(NoRoom));
    assert_eq!(card.prepare_blocks(Blocks { size: 0, ..blocks }), Err(NoRoom));
    assert_eq!(card.prepare_blocks(Blocks { start: &[0x22, 0x20, 7], ..blocks }), Ok(()));
    assert_eq!(card.prepare_blocks(Blocks { head: &[9; 9], ..blocks }), Ok(()));
    assert_eq!(card.prepare_blocks(blocks), Ok(()));
    assert_eq!(card.prepare_blocks(Blocks { first: 0x80, head: &[7], size: 1, memory: &[8, 9], ..blocks }), Ok(()));
    assert_eq!(card.prepare(&[], Some(&frame(&[0x0F]))), Ok(()));
    let mut asks = |bytes: &[u8]| says(&mut card, whole(bytes).bytes());
    assert_eq!(asks(&[2, 0x20, 0]), Some(whole(&[0, 1, 2])));
    assert_eq!(asks(&[2, 0x20, 2]), Some(whole(&[0, 5, 6])));
    assert_eq!(asks(&[0x22, 0x20, 7, 1]), Some(whole(&[0, 3, 4])));
    // Another memory for the same question begins where this one is long over.
    assert_eq!(asks(&[2, 0x20, 0x81]), Some(whole(&[7, 9])));
    assert_eq!(asks(&[2, 0x20, 0x82]), Some(frame(&[0x0F])));
    // What is not there is for the one to every frame.
    for other in [&[2, 0x20, 3][..], &[2, 0x20], &[2, 0x20, 0, 0], &[2, 0x21, 0]] {
        assert_eq!(asks(other), Some(frame(&[0x0F])));
    }
}
