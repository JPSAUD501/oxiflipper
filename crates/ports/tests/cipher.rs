// SPDX-License-Identifier: GPL-3.0-only

use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

use oxiflipper_ports::{Block, Direction, How, KeyDesk, KeySlot, Keys, NoCipher};

const SLOT: KeySlot = KeySlot::new(2).unwrap();
const START: Block = *b"what comes first";

/// Mixes each block with the one before, as CBC does. What stands for AES turns a block around and adds one.
fn chain(direction: Direction, start: &Block, blocks: &mut [Block]) {
    let mut before = *start;
    for block in blocks {
        let given = *block;
        match direction {
            Direction::Encrypt => {
                block.iter_mut().zip(before).for_each(|(byte, before)| *byte = (*byte ^ before).wrapping_add(1));
                block.reverse();
                before = *block;
            }
            Direction::Decrypt => {
                block.reverse();
                block.iter_mut().zip(before).for_each(|(byte, before)| *byte = byte.wrapping_sub(1) ^ before);
                before = given;
            }
        }
    }
}

/// Whoever has the chip.
async fn serve(desk: &KeyDesk) {
    loop {
        let mut question = desk.next().await;
        let How { direction, start, .. } = question.how;
        chain(direction, &start, question.blocks());
        desk.answer(Ok(question));
    }
}

fn poll<T>(work: Pin<&mut impl Future<Output = T>>) -> Poll<T> {
    work.poll(&mut Context::from_waker(Waker::noop()))
}

#[test]
fn many_blocks_are_one_chain() {
    let desk = KeyDesk::new();
    let mut server = pin!(serve(&desk));
    let mut finish = |mut work: Pin<&mut dyn Future<Output = Result<(), NoCipher>>>| {
        for _ in 0..100 {
            if let Poll::Ready(done) = poll(pin!(work.as_mut())) {
                return done;
            }
            assert!(poll(server.as_mut()).is_pending());
        }
        panic!("it never ends");
    };
    let plain: Vec<Block> = (0..2 * Keys::AT_ONCE as u8 + 1).map(|number| [number; 16]).collect();
    let mut whole = plain.clone();
    chain(Direction::Encrypt, &START, &mut whole);

    let mut blocks = plain.clone();
    assert_eq!(finish(pin!(Keys::new(&desk).encrypt(SLOT, &START, &mut blocks))), Ok(()));
    assert_eq!(blocks, whole);
    assert_eq!(finish(pin!(Keys::new(&desk).decrypt(SLOT, &START, &mut blocks))), Ok(()));
    assert_eq!(blocks, plain);
}

#[test]
fn nobody_gets_the_answer_to_a_question_that_was_given_up() {
    let desk = KeyDesk::new();
    let keys = Keys::new(&desk);
    let mut first = [[1; 16]];
    let mut second = [[2; 16]];
    let question = {
        let mut work = pin!(keys.encrypt(SLOT, &START, &mut first));
        assert!(poll(work.as_mut()).is_pending());
        let Poll::Ready(question) = poll(pin!(desk.next())) else { panic!("nobody asked") };
        question
    };
    let mut work = pin!(keys.encrypt(SLOT, &START, &mut second));
    assert!(poll(work.as_mut()).is_pending(), "the chip still works on the first");
    desk.answer(Ok(question));
    assert!(poll(work.as_mut()).is_pending(), "the answer was for somebody else");
    let Poll::Ready(mut question) = poll(pin!(desk.next())) else { panic!("the second was not asked") };
    assert_eq!(question.blocks(), [[2; 16]]);
    desk.answer(Err(NoCipher::NoKey));
    assert_eq!(poll(work), Poll::Ready(Err(NoCipher::NoKey)));
}
