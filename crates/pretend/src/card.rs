// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use oxiflipper_storage::{BLOCK, Block, Blocks, Error, Fault, Storage};

use crate::{Pause, run};

/// The blocks of an SD card. It can be pulled out, and can fail where a test wants it to.
#[derive(Clone)]
pub struct Card(Rc<RefCell<Inside>>);

struct Inside {
    /// Those that are missing are zeros, so a large card costs nothing.
    blocks: BTreeMap<u32, Block>,
    count: u32,
    is_out: bool,
    /// How many more blocks it writes before something goes wrong.
    left: Option<(usize, Fault)>,
    /// A block that it can no longer read or write.
    broken: Option<u32>,
    written: usize,
}

impl Card {
    /// 16 MB.
    const COUNT: u32 = 32 * 1024;

    pub(crate) fn new() -> Self {
        Self::with_blocks(Self::COUNT)
    }

    /// An empty one that has room for so many bytes, as a few files in a folder.
    pub fn with_room_for(bytes: usize) -> Self {
        let twice = u32::try_from(bytes / BLOCK).unwrap_or(u32::MAX).saturating_mul(2);
        Self::with_blocks(twice.max(Self::COUNT))
    }

    /// One of another size, with a file system and no files.
    ///
    /// # Panics
    ///
    /// When it is too small for a file system.
    pub fn with_blocks(count: u32) -> Self {
        let card = Self(Rc::new(RefCell::new(Inside {
            blocks: BTreeMap::new(),
            count,
            is_out: false,
            left: None,
            broken: None,
            written: 0,
        })));
        run(Storage::new(card.clone()).format("PRETEND", 0x0f11_99e5, &mut |_| {})).expect("a card of this size");
        card
    }

    pub fn pull_out(&self) {
        self.0.borrow_mut().is_out = true;
    }

    pub fn is_in(&self) -> bool {
        !self.0.borrow().is_out
    }

    /// The same card, with what it had.
    pub fn put_in(&self) {
        self.0.borrow_mut().is_out = false;
    }

    pub(crate) fn is_out(&self) -> bool {
        self.0.borrow().is_out
    }

    /// Every block after so many more fails like this, until [`Card::heal`]. One that is [`Fault::Gone`] fails to read
    /// from then on, too.
    pub fn fail_after(&self, writes: usize, fault: Fault) {
        self.0.borrow_mut().left = Some((writes, fault));
    }

    /// Breaks a block.
    pub fn damage(&self, block: u32) {
        self.0.borrow_mut().broken = Some(block);
    }

    pub fn heal(&self) {
        let mut inside = self.0.borrow_mut();
        inside.left = None;
        inside.broken = None;
    }

    /// How many blocks were written until now.
    pub fn written(&self) -> usize {
        self.0.borrow().written
    }

    /// What a computer finds in a file when this card is put into it now. None when there is no such file.
    ///
    /// # Panics
    ///
    /// When the files make no sense.
    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        let mut computer = self.computer();
        let mut file = match run(computer.open(path)) {
            Err(Error::NotFound) => return None,
            file => file.expect("a file"),
        };
        let mut bytes = vec![0; file.size() as usize];
        let count = run(computer.read(&mut file, 0, &mut bytes)).expect("the whole file");
        assert_eq!(count, bytes.len(), "{path} is shorter than it says");
        Some(bytes)
    }

    /// The names in a folder, as a computer shows them.
    ///
    /// # Panics
    ///
    /// When there is no such folder.
    pub fn names(&self, folder: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut each = |entry: oxiflipper_storage::Entry<'_>| {
            names.push(entry.name.to_string());
            std::ops::ControlFlow::Continue(())
        };
        run(self.computer().list(folder, oxiflipper_storage::Place::START, &mut each)).expect("a folder");
        names
    }

    /// Puts a file on the card with a computer, and the folders that it is in. The device has to mount the card again
    /// after it, as with a real one.
    ///
    /// # Panics
    ///
    /// When it does not fit.
    pub fn put(&self, path: &str, bytes: &[u8]) {
        let mut computer = Storage::new(self.clone());
        run(async {
            computer.mount().await?;
            for (at, _) in path.match_indices('/') {
                match computer.make_folder(&path[..at]).await {
                    Ok(()) | Err(Error::Exists) => {}
                    Err(error) => return Err(error),
                }
            }
            let mut save = computer.save(path).await?;
            save.write(bytes).await?;
            save.finish().await?;
            computer.unmount().await
        })
        .expect("the file is on the card");
    }

    /// Makes the entry of a file say that it is where the card has nothing. `short` is its name as the entry has it:
    /// `RADIO   OXI`. The device has to mount the card again after it.
    ///
    /// # Panics
    ///
    /// When there is no such entry.
    pub fn lose(&self, short: &[u8; 11]) {
        let mut inside = self.0.borrow_mut();
        let mut entries = inside.blocks.values_mut().flat_map(|block| block.as_chunks_mut::<32>().0);
        let entry = entries.find(|entry| entry.starts_with(short)).expect("the file is on the card");
        entry[20..22].fill(0xff);
        entry[26..28].fill(0xff);
    }

    /// How much is free, for a test to see that nothing was lost.
    ///
    /// # Panics
    ///
    /// When the card makes no sense.
    pub fn free(&self) -> u64 {
        run(self.computer().space()).expect("a table").free
    }

    /// A computer that has a copy of the card, so that looking changes nothing.
    fn computer(&self) -> Storage<Self> {
        let inside = self.0.borrow();
        let copy = Inside { blocks: inside.blocks.clone(), is_out: false, left: None, broken: None, ..*inside };
        let mut computer = Storage::new(Self(Rc::new(RefCell::new(copy))));
        run(computer.mount()).expect("a card with files");
        computer
    }
}

thread_local! {
    /// How often the call that goes on would have waited for a real card. The others have their turns for that when it is
    /// done, before whoever asked hears of it.
    static WAITS: Cell<usize> = const { Cell::new(0) };
}

fn wait() {
    WAITS.set(WAITS.get() + 1);
}

impl Inside {
    fn check(&self, number: u32) -> Result<(), Fault> {
        assert!(number < self.count, "block {number} is past the end");
        match self.left {
            _ if self.is_out => Err(Fault::Gone),
            Some((0, Fault::Gone)) => Err(Fault::Gone),
            _ if self.broken == Some(number) => Err(Fault::Damaged),
            _ => Ok(()),
        }
    }

    fn put(&mut self, number: u32, block: &Block) -> Result<(), Fault> {
        self.check(number)?;
        if let Some((left, fault)) = &mut self.left {
            *left = left.checked_sub(1).ok_or(*fault)?;
        }
        self.written += 1;
        if *block == [0; BLOCK] {
            self.blocks.remove(&number);
        } else {
            self.blocks.insert(number, *block);
        }
        Ok(())
    }
}

impl Blocks for Card {
    async fn run<T>(work: impl FnOnce() -> T) -> T {
        WAITS.set(0);
        let value = work();
        for _ in 0..WAITS.take() {
            Pause::default().await;
        }
        value
    }

    fn start(&mut self) -> Result<(), Fault> {
        wait();
        if self.0.borrow().is_out { Err(Fault::Gone) } else { Ok(()) }
    }

    fn count(&self) -> u32 {
        self.0.borrow().count
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        for (number, block) in (first..).zip(into) {
            wait();
            let inside = self.0.borrow();
            inside.check(number)?;
            *block = inside.blocks.get(&number).copied().unwrap_or([0; BLOCK]);
        }
        Ok(())
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        for (number, block) in (first..).zip(from) {
            wait();
            self.0.borrow_mut().put(number, block)?;
        }
        Ok(())
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        wait();
        (first..first + count).try_for_each(|number| self.0.borrow_mut().put(number, &[0; BLOCK]))
    }
}
