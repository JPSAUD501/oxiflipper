//! A card that is made of the specification, byte by byte. It checks every sum that it gets, and it does not forgive a
//! command that comes while it is busy, or being let go in the middle of something.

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
    BLOCK, Block, Fault,
    sd::{Cause, Detail, Line, Pace, Slot, Turn},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The first cards, up to 2 GB, which do not know the question about the voltage.
    Old,
    /// Later ones of the same size.
    Small,
    /// The same, and they refuse to hear about large cards. Upstream is ready for them.
    Stubborn,
    /// From 4 GB on.
    Large,
}

#[derive(Debug)]
pub enum Now {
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
pub struct Faults {
    /// These reads and writes, by their number, arrive with one bit changed.
    pub bad_reads: Vec<usize>,
    pub bad_writes: Vec<usize>,
    /// It says that it cannot write this block.
    pub refuses: Option<u32>,
    /// It is pulled out after so many bytes.
    pub gone_after: Option<usize>,
    /// The slot cannot tell that there is no card in it.
    pub has_no_contact: bool,
    /// It is there, and says nothing.
    pub is_mute: bool,
    /// The wires are too long for the higher speed.
    pub is_bad_at_high: bool,
    /// It says of itself that it is only for reading.
    pub is_locked: bool,
}

pub struct Fake {
    pub kind: Kind,
    pub blocks: BTreeMap<u32, Block>,
    pub count: u32,
    pub now: Now,
    pub is_idle: bool,
    pub is_started: bool,
    /// It was asked to take the higher speed.
    pub is_high: bool,
    /// How many bytes came at that speed.
    pub high_bytes: usize,
    /// How often it still says that it is not done starting.
    pub asked: u32,
    pub checks: bool,
    pub is_special: bool,
    pub command: Vec<u8>,
    pub answer: VecDeque<u8>,
    /// How long it still writes, in bytes on the bus. Waiting makes it shorter.
    pub busy: u32,
    /// And how long it takes to stop a long read.
    pub stops_for: u32,
    /// How long it still looks for a block that someone wants to read. That can be 100 ms.
    pub finds_in: u32,
    /// Until it has sent a single block, it hears no command. The specification does not say what a card does with one.
    pub is_deaf: bool,
    /// It goes on where it was after it was let go in the middle of something. Others forget what that was, and the
    /// specification allows both, because nobody may do it.
    pub remembers: bool,
    pub reads: usize,
    pub writes: usize,
    pub bytes: usize,
    pub faults: Faults,
    /// What the slot heard of calls that failed.
    pub causes: Vec<Cause>,
    pub power_cycles: u32,
    /// How often others could use the bus while it was busy.
    pub shared: u32,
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
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            blocks: BTreeMap::new(),
            count: 0x4000,
            now: Now::Waiting,
            is_idle: false,
            is_started: false,
            is_high: false,
            high_bytes: 0,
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
            causes: vec![],
            power_cycles: 0,
            shared: 0,
        }
    }

    pub fn is_gone(&self) -> bool {
        self.faults.gone_after.is_some_and(|bytes| self.bytes >= bytes)
    }

    /// It is no longer selected. That changes nothing while it is busy, and only a command ends a long read.
    fn let_go(&mut self) {
        let is_long = matches!(self.now, Now::Reading { is_many: true, .. });
        if self.busy == 0 && !self.remembers && !is_long {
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
        if self.is_gone() || self.faults.is_mute {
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
        let is_long = matches!(self.now, Now::Failed | Now::Reading { is_many: true, .. });
        if is_long && !matches!(index, 0 | 12) {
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
                self.is_high = false;
            }
            8 if self.kind != Kind::Old => more.extend([0, 0, 1, value as u8]),
            59 => self.checks = value & 1 == 1,
            55 => self.is_special = true,
            41 if is_special => {
                let hears_large = value & 0x4000_0000 != 0;
                assert!(self.kind != Kind::Large || hears_large, "it does not hear about large cards");
                if self.kind == Kind::Stubborn && hears_large {
                    self.answer.push_back(state | 4);
                    return;
                }
                self.asked = self.asked.saturating_sub(1);
                if self.asked == 0 {
                    (self.is_idle, self.is_started, state) = (false, true, 0);
                }
            }
            58 => more.extend([if self.kind == Kind::Large { 0xc0 } else { 0x80 }, 0xff, 0x80, 0]),
            _ if !self.is_started => state |= 4,
            6 if self.kind == Kind::Large => {
                assert_eq!(value, 0x80ff_fff1, "it is asked for more than the speed");
                self.is_high = true;
                let mut functions = [0u8; 64];
                functions[16] = 1;
                self.answer.push_back(state);
                self.offer_bytes(&functions);
                return;
            }
            9 => {
                let mut layout = [0u8; 16];
                if self.kind == Kind::Large {
                    layout[0] = 0x40;
                    layout[4] = 0x5b;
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
                layout[14] = u8::from(self.faults.is_locked) << 4;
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
pub struct Socket(pub Rc<RefCell<Fake>>);

pub struct Bus(Rc<RefCell<Fake>>);

pub struct Selected {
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
        match self.pace {
            Pace::Fast | Pace::High if !fake.is_started => 0xff,
            Pace::High => {
                assert!(fake.is_high, "nobody asked the card whether it can");
                fake.high_bytes += 1;
                let noise = if fake.faults.is_bad_at_high && fake.high_bytes.is_multiple_of(50) { 0x10 } else { 0 };
                fake.exchange(byte) ^ noise
            }
            Pace::Slow | Pace::Fast => fake.exchange(byte),
        }
    }
}

async fn wait(fake: &RefCell<Fake>, micros: u32) -> Result<(), Fault> {
    Pause(false).await;
    let mut fake = fake.borrow_mut();
    fake.pass(micros);
    if fake.is_gone() && !fake.faults.has_no_contact { Err(Fault::Gone) } else { Ok(()) }
}

impl Slot for Socket {
    type Turn<'a> = Bus;
    type Reason = Detail;

    async fn turn(&mut self) -> Bus {
        Pause(false).await;
        Bus(self.0.clone())
    }

    async fn wake(&mut self) {
        Pause(false).await;
    }

    async fn power_cycle(&mut self) {
        Pause(false).await;
        let mut fake = self.0.borrow_mut();
        fake.power_cycles += 1;
        (fake.is_idle, fake.is_started, fake.is_high, fake.busy) = (false, false, false, 0);
        fake.now = Now::Waiting;
        fake.answer.clear();
        fake.command.clear();
    }

    async fn wait(&mut self, micros: u32) -> Result<(), Fault> {
        let is_busy = self.0.borrow().busy > 0;
        self.0.borrow_mut().shared += u32::from(is_busy);
        wait(&self.0, micros).await
    }

    fn went_wrong(&mut self, cause: Cause) {
        self.0.borrow_mut().causes.push(cause);
    }
}

impl Turn for Bus {
    type Line<'a> = Selected;

    fn select(&mut self, pace: Pace) -> Selected {
        Selected { fake: self.0.clone(), pace }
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

    async fn wait(&mut self, micros: u32) -> Result<(), Fault> {
        wait(&self.fake, micros).await
    }
}

struct Pause(bool);

impl Future for Pause {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) { Poll::Ready(()) } else { Poll::Pending }
    }
}

pub fn run_for<T>(polls: usize, future: impl Future<Output = T>) -> Option<T> {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    for _ in 0..polls {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return Some(value);
        }
    }
    None
}

pub fn run<T>(future: impl Future<Output = T>) -> T {
    run_for(usize::MAX, future).unwrap()
}
