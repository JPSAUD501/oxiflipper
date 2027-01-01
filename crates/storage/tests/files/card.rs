//! A card in memory that can be pulled out, refuse a write, and answer as slowly as a test wants.

#[path = "../fake_card/pauses.rs"]
mod pauses;

use std::{cell::RefCell, collections::BTreeMap, future::Future, rc::Rc};

use oxiflipper_storage::{BLOCK, Block, Blocks, Fault};

use pauses::{pause, work};
pub use pauses::{run, run_for};

/// The blocks of a card. Those that are missing are zeros, so a card of 64 GB costs nothing.
#[derive(Clone, PartialEq)]
pub struct Image {
    pub blocks: BTreeMap<u32, Block>,
    pub count: u32,
}

impl Image {
    pub fn empty(count: u32) -> Self {
        Self { blocks: BTreeMap::new(), count }
    }

    /// As the lab saves them: how many blocks there are, and then each one that is not zeros, with its number.
    pub fn load(bytes: &[u8]) -> Self {
        let (count, rest) = bytes.split_first_chunk::<4>().expect("a count");
        let blocks = rest.as_chunks::<{ 4 + BLOCK }>().0.iter().map(|chunk| {
            let (number, block) = chunk.split_first_chunk::<4>().expect("a number");
            (u32::from_le_bytes(*number), block.try_into().expect("a block"))
        });
        Self { blocks: blocks.collect(), count: u32::from_le_bytes(*count) }
    }

    pub fn get(&self, number: u32) -> Block {
        self.blocks.get(&number).copied().unwrap_or([0; BLOCK])
    }
}

pub struct Inside {
    pub image: Image,
    /// How many more blocks it writes before something goes wrong.
    pub left: Option<(usize, Fault)>,
    /// A block that it can no longer read or write.
    pub broken: Option<u32>,
    /// How long all of it took until now, in microseconds.
    pub micros: u64,
}

/// What a card takes at 16 MHz: for a block, to find what is read, and to be done with what was written. None of it was
/// measured. The first is what `sd.rs` counts with, and the other two are of a middling card.
const BLOCK_MICROS: u64 = 300;
const FIND_MICROS: u64 = 200;
const DONE_MICROS: u64 = 1000;
/// How many blocks go in one command.
const RUN: u64 = 32;

/// Several can hold the same card, as the one who tests and the one who is tested.
#[derive(Clone)]
pub struct Ram(pub Rc<RefCell<Inside>>);

impl Ram {
    pub fn new(image: Image) -> Self {
        Self(Rc::new(RefCell::new(Inside { image, left: None, broken: None, micros: 0 })))
    }

    pub fn image(&self) -> Image {
        self.0.borrow().image.clone()
    }

    pub fn fail_after(&self, writes: usize, fault: Fault) {
        self.0.borrow_mut().left = Some((writes, fault));
    }

    /// How many blocks it wrote since [`Ram::fail_after`] with all that there are.
    pub fn written(&self) -> usize {
        self.0.borrow().left.map_or(0, |(left, _)| usize::MAX - left)
    }

    /// Something went wrong since [`Ram::fail_after`].
    pub fn has_failed(&self) -> bool {
        self.0.borrow().left.is_some_and(|(left, _)| left == 0)
    }

    pub fn heal(&self) {
        self.0.borrow_mut().left = None;
    }

    /// How long something keeps the card.
    pub fn time<T>(&self, work: impl FnOnce() -> T) -> (T, u64) {
        let before = self.0.borrow().micros;
        let result = work();
        (result, self.0.borrow().micros - before)
    }

    fn take(&self, count: usize, per_command: u64) {
        let count = count as u64;
        self.0.borrow_mut().micros += count.div_ceil(RUN) * per_command + count * BLOCK_MICROS;
    }

    fn put(&self, number: u32, block: &Block) -> Result<(), Fault> {
        let mut inside = self.0.borrow_mut();
        assert!(number < inside.image.count, "block {number} is past the end");
        if inside.broken == Some(number) {
            return Err(Fault::Damaged);
        }
        if let Some((left, fault)) = &mut inside.left {
            *left = left.checked_sub(1).ok_or(*fault)?;
        }
        if *block == [0; BLOCK] {
            inside.image.blocks.remove(&number);
        } else {
            inside.image.blocks.insert(number, *block);
        }
        Ok(())
    }
}

impl Blocks for Ram {
    fn run<T>(call: impl FnOnce() -> T) -> impl Future<Output = T> {
        work(call)
    }

    fn start(&mut self) -> Result<(), Fault> {
        pause()?;
        Ok(())
    }

    fn count(&self) -> u32 {
        self.0.borrow().image.count
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        self.take(into.len(), FIND_MICROS);
        for (number, block) in (first..).zip(into) {
            pause()?;
            let inside = self.0.borrow();
            if matches!(inside.left, Some((0, Fault::Gone))) {
                return Err(Fault::Gone);
            }
            assert!(number < inside.image.count, "block {number} is past the end");
            if inside.broken == Some(number) {
                return Err(Fault::Damaged);
            }
            *block = inside.image.get(number);
        }
        pause()?;
        Ok(())
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        self.take(from.len(), DONE_MICROS);
        for (number, block) in (first..).zip(from) {
            pause()?;
            self.put(number, block)?;
        }
        pause()?;
        Ok(())
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.take(count as usize, DONE_MICROS);
        for number in first..first + count {
            // Long stretches of zeros are not what is being tested.
            if number < first + 4 {
                pause()?;
            }
            self.put(number, &[0; BLOCK])?;
        }
        pause()?;
        Ok(())
    }
}
