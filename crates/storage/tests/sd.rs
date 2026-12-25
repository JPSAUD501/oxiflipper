//! The protocol of the card, against one that is made of the specification, byte by byte. It checks every sum that it
//! gets, and it does not forgive a command that comes while it is busy, or being let go in the middle of something.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    future::Future,
    pin::{Pin, pin},
    rc::Rc,
    task::{Context, Poll, Waker},
};

use oxiflipper_storage::{
    BLOCK, Block, Blocks, Error, Fault, Storage,
    sd::{Card, Line, Pace, Slot},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// The first cards, up to 2 GB, which do not know the question about the voltage.
    Old,
    /// Later ones of the same size.
    Small,
    /// From 4 GB on.
    Large,
}

#[derive(Debug)]
enum Now {
    Waiting,
    Reading {
        at: u32,
        is_many: bool,
    },
    /// It waits for a block, or has a part of it.
    Writing {
        at: u32,
        is_many: bool,
        bytes: Option<Vec<u8>>,
    },
    /// A block of a long write was wrong. It takes no more of them, and only a command ends this.
    Failed,
}

/// What is wrong with the card in a test.
#[derive(Default)]
struct Faults {
    /// These reads and writes, by their number, arrive with one bit changed.
    bad_reads: Vec<usize>,
    bad_writes: Vec<usize>,
    /// It says that it cannot write this block.
    refuses: Option<u32>,
    /// It is pulled out after so many bytes.
    gone_after: Option<usize>,
}

struct Fake {
    kind: Kind,
    blocks: BTreeMap<u32, Block>,
    count: u32,
    now: Now,
    is_idle: bool,
    is_started: bool,
    /// How often it still says that it is not done starting.
    asked: u32,
    checks: bool,
    is_special: bool,
    command: Vec<u8>,
    answer: VecDeque<u8>,
    /// How long it still writes, in bytes on the bus. Waiting makes it shorter.
    busy: u32,
    /// And how long it takes to stop a long read.
    stops_for: u32,
    /// How long it still looks for a block that someone wants to read. That can be 100 ms.
    finds_in: u32,
    /// Until it has sent a single block, it hears no command. The specification does not say what a card does with one.
    is_deaf: bool,
    /// It goes on where it was after it was let go in the middle of something. Others forget what that was, and the
    /// specification allows both, because nobody may do it.
    remembers: bool,
    reads: usize,
    writes: usize,
    bytes: usize,
    faults: Faults,
    power_cycles: u32,
    /// How often others could use the bus while it was selected.
    shared: u32,
}

fn crc(bits: u32, by: u32, bytes: &[u8]) -> u32 {
    let mut sum = 0;
    for bit in bytes.iter().flat_map(|byte| (0..8).rev().map(move |n| u32::from(byte >> n & 1))) {
        let top = sum >> (bits - 1) & 1;
        sum = (sum << 1) & ((1 << bits) - 1);
        if top ^ bit == 1 {
            sum ^= by;
        }
    }
    sum
}

impl Fake {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            blocks: BTreeMap::new(),
            count: 0x4000,
            now: Now::Waiting,
            is_idle: false,
            is_started: false,
            asked: 3,
            checks: false,
            is_special: false,
            command: vec![],
            answer: VecDeque::new(),
            busy: 0,
            stops_for: 0,
            finds_in: 0,
            is_deaf: false,
            remembers: false,
            reads: 0,
            writes: 0,
            bytes: 0,
            faults: Faults::default(),
            power_cycles: 0,
            shared: 0,
        }
    }

    fn is_gone(&self) -> bool {
        self.faults.gone_after.is_some_and(|bytes| self.bytes >= bytes)
    }

    /// It is no longer selected. Only while it is busy does that change nothing.
    fn let_go(&mut self) {
        if self.busy == 0 && !self.remembers {
            self.now = Now::Waiting;
            self.answer.clear();
            self.command.clear();
        }
    }

    fn pass(&mut self, micros: u32) {
        self.busy = self.busy.saturating_sub(micros);
        self.finds_in = self.finds_in.saturating_sub(micros);
    }

    /// One byte in each direction, at the same time.
    fn exchange(&mut self, byte: u8) -> u8 {
        self.bytes += 1;
        if self.is_gone() {
            return 0xff;
        }
        if self.busy > 0 && self.answer.is_empty() {
            self.busy -= 1;
            assert_eq!(byte, 0xff, "it got something while it was busy");
            return 0;
        }
        let is_sending = matches!(self.now, Now::Reading { is_many: false, .. }) && !self.answer.is_empty();
        // What is left to send is the mark, the block and its sum.
        let is_looking = self.finds_in > 0 && self.answer.len() == BLOCK + 3;
        self.finds_in -= u32::from(is_looking);
        let out = if is_looking { 0xff } else { self.answer.pop_front().unwrap_or(0xff) };
        if is_sending && self.is_deaf {
            return out;
        }
        if let Now::Reading { at, is_many: true } = self.now
            && self.answer.is_empty()
        {
            self.now = Now::Reading { at: at + 1, is_many: true };
            self.offer(at + 1);
        }
        if let Now::Writing { at, is_many, bytes } = &mut self.now {
            let (at, is_many) = (*at, *is_many);
            let Some(block) = bytes else {
                match byte {
                    0xfc if is_many => *bytes = Some(vec![]),
                    0xfd if is_many => {
                        self.now = Now::Waiting;
                        self.answer.push_back(0xff);
                        self.busy = 5;
                    }
                    0xfe if !is_many => *bytes = Some(vec![]),
                    _ => {}
                }
                return out;
            };
            block.push(byte);
            if block.len() == BLOCK + 2 {
                let mut block = std::mem::take(block);
                self.writes += 1;
                if self.faults.bad_writes.contains(&self.writes) {
                    block[100] ^= 4;
                }
                let is_right = crc(16, 0x1021, &block) == 0;
                self.now = if is_many { Now::Failed } else { Now::Waiting };
                if !is_right {
                    self.answer.push_back(0xeb);
                } else if self.faults.refuses == Some(at) || at >= self.count {
                    self.answer.push_back(0xed);
                } else {
                    if is_many {
                        self.now = Now::Writing { at: at + 1, is_many, bytes: None };
                    }
                    self.blocks.insert(at, block[..BLOCK].try_into().unwrap());
                    self.answer.push_back(0xe5);
                    self.busy = 40;
                }
            }
            return out;
        }
        if self.command.is_empty() && byte & 0xc0 != 0x40 {
            return out;
        }
        self.command.push(byte);
        if self.command.len() == 6 {
            let command = std::mem::take(&mut self.command);
            self.obey(command[0] & 0x3f, u32::from_be_bytes(command[1..5].try_into().unwrap()), &command);
        }
        out
    }

    fn offer(&mut self, at: u32) {
        // The first bytes are the time that it takes to find the block.
        self.answer.extend([0xff; 3]);
        if at >= self.count {
            self.answer.push_back(0x08);
            return;
        }
        self.reads += 1;
        let block = self.blocks.get(&at).copied().unwrap_or([0; BLOCK]);
        self.offer_bytes(&block);
        if self.faults.bad_reads.contains(&self.reads) {
            let last = self.answer.len() - 100;
            self.answer[last] ^= 0x10;
        }
    }

    fn offer_bytes(&mut self, bytes: &[u8]) {
        self.answer.push_back(0xfe);
        self.answer.extend(bytes);
        self.answer.extend((crc(16, 0x1021, bytes) as u16).to_be_bytes());
    }

    fn obey(&mut self, index: u8, value: u32, command: &[u8]) {
        let is_special = std::mem::take(&mut self.is_special);
        let is_right = u32::from(command[5] >> 1) == crc(7, 0x09, &command[..5]) && command[5] & 1 == 1;
        self.answer.clear();
        if index == 12 {
            // One more byte of the block that it was sending.
            self.answer.push_back(0x00);
        }
        self.answer.push_back(0xff);
        if !is_right && (self.checks || matches!(index, 0 | 8)) {
            self.answer.push_back(0x08 | u8::from(self.is_idle));
            return;
        }
        if index != 0 && !self.is_idle && !self.is_started {
            self.answer.clear();
            return;
        }
        if matches!(self.now, Now::Failed) && !matches!(index, 0 | 12) {
            self.answer.push_back(4);
            return;
        }
        let at = if self.kind == Kind::Large { value } else { value / BLOCK as u32 };
        let mut more = vec![];
        let mut state = u8::from(self.is_idle);
        let was_busy = !matches!(self.now, Now::Waiting);
        self.now = Now::Waiting;
        match index {
            0 => {
                (self.is_idle, self.is_started, self.checks, state) = (true, false, false, 1);
            }
            8 if self.kind != Kind::Old => more.extend([0, 0, 1, value as u8]),
            59 => self.checks = value & 1 == 1,
            55 => self.is_special = true,
            41 if is_special => {
                assert!(self.kind != Kind::Large || value & 0x4000_0000 != 0, "it does not hear about large cards");
                self.asked = self.asked.saturating_sub(1);
                if self.asked == 0 {
                    (self.is_idle, self.is_started, state) = (false, true, 0);
                }
            }
            58 => more.extend([if self.kind == Kind::Large { 0xc0 } else { 0x80 }, 0xff, 0x80, 0]),
            _ if !self.is_started => state |= 4,
            9 => {
                let mut layout = [0u8; 16];
                if self.kind == Kind::Large {
                    layout[0] = 0x40;
                    layout[7..10].copy_from_slice(&(self.count / 1024 - 1).to_be_bytes()[1..]);
                } else {
                    // Blocks of 1024 bytes, 512 at a time.
                    let size = self.count * 512 / 1024 / 512 - 1;
                    layout[5] = 10;
                    layout[6] = (size >> 10) as u8;
                    layout[7] = (size >> 2) as u8;
                    layout[8] = (size << 6) as u8;
                    layout[9] = 7 >> 1;
                    layout[10] = 7 << 7;
                }
                self.answer.push_back(state);
                self.offer_bytes(&layout);
                return;
            }
            10 => {
                self.answer.push_back(state);
                self.offer_bytes(&[3, b'S', b'D', b'S', b'C', b'3', b'2', b'G', 0x80, 0, 0, 0, 7, 1, 0xa3, 1]);
                return;
            }
            12 if was_busy => self.busy = self.stops_for,
            13 => more.push(0),
            16 if self.kind != Kind::Large => assert_eq!(value, 512),
            17 | 18 => {
                self.answer.push_back(state);
                self.now = Now::Reading { at, is_many: index == 18 };
                self.offer(at);
                return;
            }
            24 | 25 => {
                self.now = Now::Writing { at, is_many: index == 25, bytes: None };
            }
            _ => state |= 4,
        }
        self.answer.push_back(state);
        if state & 4 == 0 {
            self.answer.extend(more);
        }
    }
}

#[derive(Clone)]
struct Socket(Rc<RefCell<Fake>>);

struct Selected {
    fake: Rc<RefCell<Fake>>,
    pace: Pace,
}

impl Drop for Selected {
    fn drop(&mut self) {
        self.fake.borrow_mut().let_go();
    }
}

impl Selected {
    /// A card that did not start yet does not follow a fast clock.
    fn exchange(&self, byte: u8) -> u8 {
        let mut fake = self.fake.borrow_mut();
        if fake.is_started || self.pace == Pace::Slow { fake.exchange(byte) } else { 0xff }
    }
}

impl Slot for Socket {
    type Line<'a> = Selected;

    async fn select(&mut self, pace: Pace) -> Selected {
        Pause(false).await;
        Selected { fake: self.0.clone(), pace }
    }

    async fn wake(&mut self) {
        Pause(false).await;
    }

    async fn power_cycle(&mut self) {
        Pause(false).await;
        let mut fake = self.0.borrow_mut();
        fake.power_cycles += 1;
        (fake.is_idle, fake.is_started, fake.busy, fake.now) = (false, false, 0, Now::Waiting);
        fake.answer.clear();
        fake.command.clear();
    }

    async fn wait(&mut self, micros: u32) {
        Pause(false).await;
        let mut fake = self.0.borrow_mut();
        fake.pass(micros);
    }
}

impl Line for Selected {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        // A transfer can be dropped at any of its bytes. A few of them stand for all.
        for (n, &byte) in bytes.iter().enumerate() {
            if n % 97 == 0 {
                Pause(false).await;
            }
            self.exchange(byte);
        }
        Ok(())
    }

    async fn read(&mut self, into: &mut [u8]) -> Result<(), Fault> {
        for (n, byte) in into.iter_mut().enumerate() {
            if n % 97 == 0 {
                Pause(false).await;
            }
            *byte = self.exchange(0xff);
        }
        Ok(())
    }

    async fn wait(&mut self, micros: u32) {
        Pause(false).await;
        self.fake.borrow_mut().pass(micros);
    }

    async fn step_aside(&mut self, micros: u32) {
        self.fake.borrow_mut().let_go();
        // Here is where the display would use the bus.
        Pause(false).await;
        let mut fake = self.fake.borrow_mut();
        fake.shared += 1;
        fake.pass(micros);
    }
}

struct Pause(bool);

impl Future for Pause {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) { Poll::Ready(()) } else { Poll::Pending }
    }
}

fn run_for<T>(polls: usize, future: impl Future<Output = T>) -> Option<T> {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    for _ in 0..polls {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return Some(value);
        }
    }
    None
}

fn run<T>(future: impl Future<Output = T>) -> T {
    run_for(usize::MAX, future).unwrap()
}

fn started(kind: Kind) -> (Socket, Card<Socket>) {
    let socket = Socket(Rc::new(RefCell::new(Fake::new(kind))));
    let mut card = Card::new(socket.clone());
    run(card.start()).unwrap();
    (socket, card)
}

fn blocks(seed: u8, count: usize) -> Vec<Block> {
    (0..count).map(|n| std::array::from_fn(|at| (at as u8).wrapping_mul(seed) ^ n as u8)).collect()
}

const KINDS: [Kind; 3] = [Kind::Old, Kind::Small, Kind::Large];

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
fn an_empty_slot_and_a_card_that_is_pulled_out() {
    let socket = Socket(Rc::new(RefCell::new(Fake::new(Kind::Large))));
    socket.0.borrow_mut().faults.gone_after = Some(0);
    assert_eq!(run(Card::new(socket).start()), Err(Fault::Gone));

    for bytes in (0..5000).step_by(61) {
        let (socket, mut card) = started(Kind::Large);
        let now = socket.0.borrow().bytes;
        socket.0.borrow_mut().faults.gone_after = Some(now + bytes);
        let result = run(async {
            card.write(3, &blocks(5, 4)).await?;
            card.read(3, &mut [[0; BLOCK]; 4]).await
        });
        assert!(matches!(result, Ok(()) | Err(Fault::Gone)), "{bytes}: {result:?}");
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
    let mut files = Storage::new(card);
    run(files.format("", 1, &mut |_| {})).unwrap();
    run(files.create("ours")).unwrap();
    let mut elsewhere = Storage::new(Card::new(socket.clone()));
    run(elsewhere.mount()).unwrap();
    run(elsewhere.create("theirs")).unwrap();
    run(elsewhere.unmount()).unwrap();
    run(socket.clone().power_cycle());
    assert_eq!(run(files.create("later")).err(), Some(Error::Gone));
    run(files.mount()).unwrap();
    run(files.create("later")).unwrap();
    for path in ["ours", "theirs", "later"] {
        assert!(run(files.stat(path)).is_ok(), "{path}");
    }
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
    let mut files = Storage::new(card);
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
        files = Storage::new(Card::new(socket.clone()));
        run(files.mount()).unwrap();
        let (one, other) = (run(files.stat("tv.ir")), run(files.stat("a much longer name for it.ir")));
        assert!(one.is_ok() != other.is_ok(), "{polls}: {one:?} {other:?}");
        if other.is_ok() {
            run(files.rename("a much longer name for it.ir", "tv.ir")).unwrap();
        }
        assert_eq!(run(files.stat("tv.ir")).unwrap().size, 9 * 512, "{polls}");
    }
}
