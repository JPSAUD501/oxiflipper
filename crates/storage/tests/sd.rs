//! The protocol of the card, against one that is made of the specification.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{cell::RefCell, rc::Rc};

use oxiflipper_storage::{
    BLOCK, Block, Blocks, Error, Fault, Storage,
    sd::{self, Cause, Identity, Slot, What},
};

mod fake_card;

use fake_card::{Fake, Faults, Kind, Socket, run, run_for};

/// The driver, with calls that can be dropped.
struct Card(sd::Card<Socket>);

impl Card {
    fn new(socket: Socket) -> Self {
        Self(sd::Card::new(socket))
    }

    async fn start(&mut self) -> Result<(), Fault> {
        fake_card::work(|| self.0.start()).await
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        fake_card::work(|| self.0.read(first, into)).await
    }

    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        fake_card::work(|| self.0.write(first, from)).await
    }

    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        fake_card::work(|| self.0.zero(first, count)).await
    }

    fn count(&self) -> u32 {
        self.0.count()
    }

    fn identity(&self) -> Option<Identity> {
        self.0.identity()
    }
}

fn started(kind: Kind) -> (Socket, Card) {
    let socket = Socket(Rc::new(RefCell::new(Fake::new(kind))));
    let mut card = Card::new(socket.clone());
    run(card.start()).unwrap();
    (socket, card)
}

fn blocks(seed: u8, count: usize) -> Vec<Block> {
    (0..count).map(|n| std::array::from_fn(|at| (at as u8).wrapping_mul(seed) ^ n as u8)).collect()
}

const KINDS: [Kind; 4] = [Kind::Old, Kind::Small, Kind::Stubborn, Kind::Large];

#[test]
fn every_kind_of_card_starts_and_keeps_blocks() {
    for kind in KINDS {
        let (_, mut card) = started(kind);
        assert_eq!(card.count(), 0x4000, "{kind:?}");
        let identity = card.identity().unwrap();
        assert_eq!((identity.maker(), &identity.product(), identity.serial()), (3, b"SC32G", 7), "{kind:?}");
        assert_eq!((identity.revision(), identity.made()), ((8, 0), (2026, 3)), "{kind:?}");
        for (at, count) in [(0, 1), (5, 7), (0x3ffe, 2)] {
            let from = blocks(3, count);
            run(card.write(at, &from)).unwrap();
            let mut into = vec![[0; BLOCK]; count];
            run(card.read(at, &mut into)).unwrap();
            assert!(from == into, "{kind:?} at {at}");
        }
        run(card.zero(6, 3)).unwrap();
        let mut into = [[1; BLOCK]; 7];
        run(card.read(5, &mut into)).unwrap();
        assert!(into[0] == blocks(3, 7)[0] && into[1..4] == [[0; BLOCK]; 3] && into[4] == blocks(3, 7)[4]);
        assert_eq!(run(card.read(0x3fff, &mut into)), Err(Fault::Damaged), "{kind:?}");
    }
}

/// It can take as long as it wants to, and the display goes on meanwhile.
#[test]
fn a_card_that_is_slow_to_stop_is_waited_for() {
    for busy in [0, 4, 20, 700] {
        let (socket, mut card) = started(Kind::Large);
        run(card.write(20, &blocks(5, 5))).unwrap();
        assert!(socket.0.borrow().shared >= 5);
        socket.0.borrow_mut().stops_for = busy;
        let mut into = [[0; BLOCK]; 5];
        run(card.read(20, &mut into)).unwrap();
        run(card.read(22, &mut into[..1])).unwrap();
        assert!(into[0] == into[2], "{busy}");
        run(card.read(20, &mut into)).unwrap();
        run(card.write(20, &blocks(7, 1))).unwrap();
        run(card.read(20, &mut into)).unwrap();
        assert!(into[0] == blocks(7, 1)[0] && into[1..] == blocks(5, 5)[1..], "{busy}");
    }
}

#[test]
fn a_card_goes_faster_when_it_can_and_the_wires_do() {
    for (kind, is_bad) in [(Kind::Old, false), (Kind::Large, false), (Kind::Large, true)] {
        let (socket, mut card) = started(kind);
        socket.0.borrow_mut().faults.is_bad_at_high = is_bad;
        let mut into = [[0; BLOCK]; 9];
        run(card.write(20, &blocks(5, 9))).unwrap();
        run(card.read(20, &mut into)).unwrap();
        assert!(into[..] == blocks(5, 9), "{kind:?}, {is_bad}");
        let high_bytes = socket.0.borrow().high_bytes;
        assert_eq!(high_bytes > 18 * BLOCK, kind == Kind::Large && !is_bad);
    }
}

#[test]
fn a_bad_contact_is_tried_again() {
    let (socket, mut card) = started(Kind::Large);
    let from = blocks(5, 6);
    socket.0.borrow_mut().faults.bad_writes = vec![3, 5];
    run(card.write(10, &from)).unwrap();
    socket.0.borrow_mut().faults.bad_reads = vec![2, 4, 5];
    let mut into = [[0; BLOCK]; 6];
    run(card.read(10, &mut into)).unwrap();
    assert!(from == into);
    // And when it does not get better, it is said.
    socket.0.borrow_mut().faults.bad_reads = (0..100).collect();
    assert_eq!(run(card.read(10, &mut into)), Err(Fault::Damaged));
    socket.0.borrow_mut().faults = Faults::default();
    run(card.read(10, &mut into)).unwrap();
}

#[test]
fn a_block_that_the_card_refuses_leaves_the_others() {
    let (socket, mut card) = started(Kind::Large);
    socket.0.borrow_mut().faults.refuses = Some(12);
    assert_eq!(run(card.write(10, &blocks(5, 6))), Err(Fault::Damaged));
    let mut into = [[1; BLOCK]; 3];
    run(card.read(10, &mut into)).unwrap();
    assert!(into[..2] == blocks(5, 2) && into[2] == [0; BLOCK]);
}

#[test]
fn the_cause_of_a_trouble_is_said_once() {
    let (socket, mut card) = started(Kind::Large);
    let heard = || std::mem::take(&mut socket.0.borrow_mut().causes);
    // What another try puts right is no trouble.
    socket.0.borrow_mut().faults.bad_writes = vec![3];
    run(card.write(10, &blocks(5, 6))).unwrap();
    assert_eq!(heard(), []);

    socket.0.borrow_mut().faults.refuses = Some(12);
    for _ in 0..3 {
        run(card.write(10, &blocks(5, 6))).unwrap_err();
    }
    let refused = Cause { what: What::Refused, command: Some(25), answer: Some(0x0d), block: Some(12), tries: 1 };
    assert_eq!(heard(), [refused]);
    socket.0.borrow_mut().faults.bad_reads = (0..100).collect();
    run(card.read(11, &mut [[0; BLOCK]])).unwrap_err();
    let garbled = Cause { what: What::Garbled, command: Some(17), answer: None, block: Some(11), tries: 4 };
    assert_eq!(heard(), [garbled]);
    run(card.read(u32::MAX, &mut [[0; BLOCK]])).unwrap_err();
    assert_eq!(heard()[0].to_string(), "CMD17 at block 4294967295: the card ends before it, tries: 0");

    // Whoever mounts it tries that again and again.
    socket.0.borrow_mut().faults.is_mute = true;
    run(card.read(11, &mut [[0; BLOCK]])).unwrap_err();
    assert_eq!(heard().len(), 1);
    for _ in 0..3 {
        run(card.start()).unwrap_err();
    }
    let silent = Cause { what: What::Silent, command: Some(0), answer: None, block: None, tries: 2 };
    assert_eq!(heard(), [silent]);
}

#[test]
fn an_empty_slot_and_a_card_that_is_pulled_out() {
    for has_no_contact in [false, true] {
        let socket = Socket(Rc::new(RefCell::new(Fake::new(Kind::Large))));
        (socket.0.borrow_mut().faults.gone_after, socket.0.borrow_mut().faults.has_no_contact) =
            (Some(0), has_no_contact);
        assert_eq!(run(Card::new(socket.clone()).start()), Err(Fault::Gone));
        assert_eq!(socket.0.borrow().causes.len(), usize::from(has_no_contact));
        // Nobody asks an empty slot again and again.
        assert_eq!(socket.0.borrow().power_cycles, u32::from(has_no_contact));
    }

    // The one that goes faster is tried again after any trouble, and the other is not.
    let ways = [Kind::Old, Kind::Large].into_iter().flat_map(|kind| [(kind, false), (kind, true)]);
    for (bytes, (kind, has_no_contact)) in (0..5000).flat_map(|bytes| ways.clone().map(move |way| (bytes, way))) {
        let (socket, mut card) = started(kind);
        socket.0.borrow_mut().faults.has_no_contact = has_no_contact;
        let now = socket.0.borrow().bytes;
        socket.0.borrow_mut().faults.gone_after = Some(now + bytes);
        let result = run(async {
            card.write(3, &blocks(5, 4)).await?;
            card.read(3, &mut [[0; BLOCK]; 4]).await
        });
        assert!(matches!(result, Ok(()) | Err(Fault::Gone)), "{kind:?}, {bytes}: {result:?}");
        if result.is_ok() {
            continue;
        }
        assert_eq!(card.count(), 0);
        // It comes back only when someone asks for it.
        socket.0.borrow_mut().faults.gone_after = None;
        assert_eq!(run(card.read(3, &mut [[0; BLOCK]; 1])), Err(Fault::Gone));
        run(card.start()).unwrap();
        run(card.read(3, &mut [[0; BLOCK]; 1])).unwrap();
    }
}

/// Someone can be quick: the card is back before anyone asked for it. What was known of its files is then old, also
/// when it is the same card.
#[test]
fn a_card_that_comes_back_is_mounted_again() {
    let (socket, card) = started(Kind::Large);
    let mut files = Storage::new(card.0);
    run(files.format("", 1, &mut |_| {})).unwrap();
    run(files.create("ours")).unwrap();
    let mut elsewhere = Storage::new(sd::Card::new(socket.clone()));
    run(elsewhere.mount()).unwrap();
    run(elsewhere.create("theirs")).unwrap();
    run(elsewhere.unmount()).unwrap();
    socket.clone().power_cycle().unwrap();
    assert_eq!(run(files.create("later")).err(), Some(Error::Gone));
    run(files.mount()).unwrap();
    run(files.create("later")).unwrap();
    for path in ["ours", "theirs", "later"] {
        assert!(run(files.stat(path)).is_ok(), "{path}");
    }
}

#[test]
fn a_card_that_is_only_for_reading_is_read_and_says_so_when_it_is_changed() {
    let (socket, card) = started(Kind::Large);
    let mut files = Storage::new(card.0);
    run(files.format("", 1, &mut |_| {})).unwrap();
    run(files.create("ours")).unwrap();
    run(files.unmount()).unwrap();

    socket.0.borrow_mut().faults.is_locked = true;
    let before = socket.0.borrow().blocks.clone();
    let mut files = Storage::new(sd::Card::new(socket.clone()));
    run(files.mount()).unwrap();
    assert!(run(files.stat("ours")).is_ok());
    assert_eq!(run(files.create("theirs")).err(), Some(Error::Locked));
    assert_eq!(run(files.delete("ours")).err(), Some(Error::Locked));
    run(files.unmount()).unwrap();
    assert_eq!(run(files.format("", 1, &mut |_| {})).err(), Some(Error::Locked));
    assert!(socket.0.borrow().blocks == before);
}

/// A block of zeros that is still on its way looks like a card that is busy.
#[test]
fn a_dropped_read_of_zeros_is_not_waited_for() {
    for count in [1, 5] {
        let mut waits = vec![];
        for polls in 1.. {
            let (socket, mut card) = started(Kind::Large);
            socket.0.borrow_mut().remembers = true;
            if run_for(polls, card.read(20, &mut vec![[1; BLOCK]; count])).is_some() {
                break;
            }
            run(card.read(20, &mut [[1; BLOCK]])).unwrap();
            waits.push(socket.0.borrow().shared);
        }
        // Only in the command that stops it can nobody tell.
        assert!(waits.iter().filter(|&&waits| waits > 0).count() <= 1, "{count} blocks: {waits:?}");
    }
}

#[test]
fn a_read_can_be_dropped_while_the_card_looks_for_the_block() {
    for (is_deaf, remembers) in [(false, false), (false, true), (true, true)] {
        for polls in (1..).step_by(13) {
            let (socket, mut card) = started(Kind::Large);
            run(card.write(20, &blocks(5, 2))).unwrap();
            {
                let mut fake = socket.0.borrow_mut();
                (fake.remembers, fake.is_deaf, fake.finds_in) = (remembers, is_deaf, 100_000);
            }
            let mut into = [[0; BLOCK]];
            if run_for(polls, card.read(20, &mut into)).is_some() {
                assert!(into == blocks(5, 1)[..]);
                break;
            }
            let result = run(card.read(21, &mut into));
            assert_eq!(result, Ok(()), "deaf {is_deaf}, remembers {remembers}, {polls}");
            assert!(into[0] == blocks(5, 2)[1], "deaf {is_deaf}, remembers {remembers}, {polls}");
        }
    }
}

#[test]
fn a_dropped_transfer_leaves_whole_blocks_and_a_card_that_answers() {
    for (kind, remembers) in KINDS.into_iter().flat_map(|kind| [(kind, false), (kind, true)]) {
        let (before, after) = (blocks(5, 5), blocks(9, 5));
        for count in [1, 5] {
            for polls in 1.. {
                let (socket, mut card) = started(kind);
                (socket.0.borrow_mut().remembers, socket.0.borrow_mut().stops_for) = (remembers, 50);
                run(card.write(20, &before)).unwrap();
                if run_for(polls, card.write(20, &after[..count])).is_some() {
                    break;
                }
                // What puts it right can be dropped too.
                run_for(polls % 40, card.read(20, &mut [[0; BLOCK]; 2]));
                let mut into = [[0; BLOCK]; 5];
                run(card.read(20, &mut into)).unwrap();
                let taken = into.iter().zip(&after).take_while(|(is, new)| is == new).count();
                assert!(into[taken..] == before[taken..], "{kind:?}, {count} blocks, {polls}");
                run(card.write(30, &after)).unwrap();
                run(card.read(30, &mut into)).unwrap();
                assert!(into == after[..], "{kind:?}, {count} blocks, {polls}");
                assert_eq!(socket.0.borrow().power_cycles, 0, "{kind:?}, {count} blocks, {polls}");
            }
        }
    }
}

/// The device can start over while the card is in the middle of a transfer, and the card does not know that.
#[test]
fn starts_a_card_that_was_left_in_the_middle() {
    for (count, remembers) in [(1, false), (5, false), (1, true), (5, true)] {
        for is_write in [false, true] {
            for polls in 1.. {
                let (socket, mut card) = started(Kind::Large);
                (socket.0.borrow_mut().remembers, socket.0.borrow_mut().stops_for) = (remembers, 50);
                let mut into = [[0; BLOCK]; 5];
                let done = if is_write {
                    run_for(polls, card.write(20, &blocks(5, count))).is_some()
                } else {
                    run_for(polls, card.read(20, &mut into[..count])).is_some()
                };
                if done {
                    break;
                }
                let mut again = Card::new(socket);
                assert_eq!(run(again.start()), Ok(()), "{count} blocks, {polls}");
                run(again.read(20, &mut into)).unwrap();
            }
        }
    }
}

#[test]
fn files_on_a_card() {
    let (socket, card) = started(Kind::Large);
    let mut files = Storage::new(card.0);
    run(files.format("Flipper SD", 1, &mut |_| {})).unwrap();
    run(async {
        let mut save = files.save("tv.ir").await.unwrap();
        for part in blocks(5, 9) {
            save.write(&part).await.unwrap();
        }
        save.finish().await.unwrap();
    });
    // Dropped at any byte, and the next mount is the one of a device that starts over.
    for polls in (1..4000).step_by(7) {
        run_for(polls, files.rename("tv.ir", "a much longer name for it.ir"));
        files = Storage::new(sd::Card::new(socket.clone()));
        run(files.mount()).unwrap();
        let (one, other) = (run(files.stat("tv.ir")), run(files.stat("a much longer name for it.ir")));
        assert!(one.is_ok() != other.is_ok(), "{polls}: {one:?} {other:?}");
        if other.is_ok() {
            run(files.rename("a much longer name for it.ir", "tv.ir")).unwrap();
        }
        assert_eq!(run(files.stat("tv.ir")).unwrap().size, 9 * 512, "{polls}");
    }
}
