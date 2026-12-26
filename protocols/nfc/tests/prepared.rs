// SPDX-License-Identifier: GPL-3.0-only

//! The answers that a card has ready, and which one of them a reader gets.

use oxiflipper_nfc::{Card, Frame, Front, NoRoom, Prepared, Reply};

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
