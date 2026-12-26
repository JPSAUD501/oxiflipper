// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::future::poll_fn;
use core::task::{Context, Poll};

use crate::WakerSlot;

/// What AES works on at once.
pub type Block = [u8; 16];

/// One of the places for a key inside the chip. No program can read what is there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeySlot(u8);

impl KeySlot {
    /// Counted from 1, as ST does.
    pub const fn new(number: u8) -> Option<Self> {
        if matches!(number, 1..=100) { Some(Self(number)) } else { None }
    }

    pub const fn number(self) -> u8 {
        self.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Encrypt,
    Decrypt,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoCipher {
    /// There is no key in this slot.
    NoKey,
    /// The part of the chip that has the keys does not answer.
    Silent,
}

/// AES with the keys that nobody can read. A job uses it through [`Keys`].
///
/// There is no way here to put a key into a slot. That is done once in the life of a device, and only when the person
/// said yes.
pub trait Cipher {
    /// Works on some blocks, [`Keys::AT_ONCE`] at the most. Until it is ready it is called again with the same ones.
    fn poll_work(&self, cx: &mut Context<'_>, how: How, blocks: &mut [Block]) -> Poll<Result<(), NoCipher>>;

    /// Nobody waits for the answer anymore.
    fn give_up(&self);
}

#[derive(Clone, Copy, Debug)]
pub struct How {
    pub slot: KeySlot,
    pub direction: Direction,
    /// What the first block is mixed with.
    pub start: Block,
}

/// The keys that nobody can read, for whoever uses them.
#[derive(Clone, Copy)]
pub struct Keys<'p> {
    cipher: &'p dyn Cipher,
}

/// Lets go of a question that nobody waits for, however that came.
struct Waiting<'p>(&'p dyn Cipher);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.give_up();
    }
}

impl<'p> Keys<'p> {
    /// How many blocks go over in one question.
    pub const AT_ONCE: usize = 4;

    pub const fn new(cipher: &'p dyn Cipher) -> Self {
        Self { cipher }
    }

    /// With a key of 256 bits and each block mixed with the one before (CBC), in the order of bytes of the standard.
    /// After an error, or when it was dropped, the blocks are of no use.
    pub async fn encrypt(&self, slot: KeySlot, start: &Block, blocks: &mut [Block]) -> Result<(), NoCipher> {
        self.work(How { slot, direction: Direction::Encrypt, start: *start }, blocks).await
    }

    /// The way back from [`Keys::encrypt`].
    pub async fn decrypt(&self, slot: KeySlot, start: &Block, blocks: &mut [Block]) -> Result<(), NoCipher> {
        self.work(How { slot, direction: Direction::Decrypt, start: *start }, blocks).await
    }

    async fn work(&self, mut how: How, blocks: &mut [Block]) -> Result<(), NoCipher> {
        for blocks in blocks.chunks_mut(Self::AT_ONCE) {
            let last = |blocks: &[Block]| blocks.last().copied().unwrap_or_default();
            let before = last(blocks);
            let waiting = Waiting(self.cipher);
            poll_fn(|cx| self.cipher.poll_work(cx, how, blocks)).await?;
            drop(waiting);
            // The next ones go on from the last that is encrypted.
            how.start = match how.direction {
                Direction::Encrypt => last(blocks),
                Direction::Decrypt => before,
            };
        }
        Ok(())
    }
}

/// Where a job leaves blocks for whoever has the chip, and finds them again. Each one who asks needs one of its own.
pub struct KeyDesk {
    step: Cell<Step>,
    asker: WakerSlot,
    server: WakerSlot,
}

enum Step {
    Free,
    Asked(Question),
    Taken { is_awaited: bool },
    Answered(Result<Question, NoCipher>),
}

/// Some blocks, and what to do with them.
pub struct Question {
    pub how: How,
    blocks: [Block; Keys::AT_ONCE],
    count: usize,
}

impl Question {
    fn new(how: How, from: &[Block]) -> Self {
        let mut question = Self { how, blocks: Default::default(), count: from.len().min(Keys::AT_ONCE) };
        question.blocks().iter_mut().zip(from).for_each(|(to, from)| *to = *from);
        question
    }

    pub fn blocks(&mut self) -> &mut [Block] {
        &mut self.blocks[..self.count]
    }
}

impl Default for KeyDesk {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyDesk {
    pub const fn new() -> Self {
        Self { step: Cell::new(Step::Free), asker: WakerSlot::new(), server: WakerSlot::new() }
    }

    /// The next question, for whoever has the chip. Each has to get an [`answer`](KeyDesk::answer).
    pub async fn next(&self) -> Question {
        poll_fn(|cx| {
            self.server.register(cx.waker());
            match self.step.replace(Step::Taken { is_awaited: true }) {
                Step::Asked(question) => Poll::Ready(question),
                other => {
                    self.step.set(other);
                    Poll::Pending
                }
            }
        })
        .await
    }

    pub fn answer(&self, answer: Result<Question, NoCipher>) {
        let step = match self.step.replace(Step::Free) {
            Step::Taken { is_awaited: true } => Step::Answered(answer),
            _ => Step::Free,
        };
        self.step.set(step);
        self.asker.wake();
    }
}

impl Cipher for KeyDesk {
    fn poll_work(&self, cx: &mut Context<'_>, how: How, blocks: &mut [Block]) -> Poll<Result<(), NoCipher>> {
        match self.step.replace(Step::Free) {
            Step::Free => {
                self.step.set(Step::Asked(Question::new(how, blocks)));
                self.server.wake();
            }
            Step::Answered(answer) => {
                return Poll::Ready(answer.map(|mut question| {
                    blocks.iter_mut().zip(question.blocks()).for_each(|(to, from)| *to = *from);
                }));
            }
            // Also when it still is about a question that was given up.
            other => self.step.set(other),
        }
        self.asker.register(cx.waker());
        Poll::Pending
    }

    fn give_up(&self) {
        let step = match self.step.replace(Step::Free) {
            Step::Taken { .. } => Step::Taken { is_awaited: false },
            _ => Step::Free,
        };
        self.step.set(step);
    }
}
