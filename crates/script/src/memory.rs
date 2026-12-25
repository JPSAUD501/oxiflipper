// SPDX-License-Identifier: GPL-3.0-only

//! The one block of memory that a script lives in.
//!
//! ```text
//! | table, a word for each block | blocks, side by side | free | stack, growing down |
//! ```
//!
//! A value names a block by its number, and the table says where the block is. So a block can move without anyone who
//! holds it noticing: the collector slides every living block down over the dead ones, and the free part is always one
//! piece.
//!
//! The number stays for as long as the block lives, so the table can end no earlier than at the highest one in use. A
//! script that had thousands of values at the same time can leave a word for each of them behind, for as long as one of the
//! last is in use. What it threw away one after the other leaves nothing.
//!
//! # When it collects
//!
//! Looking for what is dead takes about as long as anything else that a script can ask for, so it never happens in the
//! middle of something. Whatever makes blocks [begins](Memory::begin), and gives up when there is no room. Then whoever
//! began [makes room](Memory::make_room) for all that it wanted, which can be a turn of its own, and does it again from the
//! start.
//!
//! For that, it changes nothing that it looks at before it has all its memory. And what it makes is safe until it ends,
//! also when nothing reaches it yet.

use core::cell::Cell;
use core::ops::Range;

use crate::fault::{Fault, Raised};
use crate::value::Value;

/// What a block holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Shape {
    /// Not in use.
    Free,
    /// An `f64`.
    Number,
    /// Bytes.
    Text,
    /// The parent, then a key and a value for each field, then [`Value::EMPTY`] up to the end.
    Object,
    /// How many elements, an object for the fields that are not elements, then the elements.
    Array,
    /// Bytes.
    Buffer,
    /// The buffer that it sees. The kind of its elements is the detail of the block.
    View,
    /// The code of a file, behind the [scope or the object](UnitWord::Names) with the names at its top.
    Unit,
    /// An object that nobody reaches any more, and whose host has to hear of it.
    Gone,
    /// Where its code is, the scope that it was made in, and its `this` if it has that from there.
    Function,
    /// The scope around it, and the values of its names.
    Scope,
}

const SHAPES: [Shape; 11] = [
    Shape::Free,
    Shape::Number,
    Shape::Text,
    Shape::Object,
    Shape::Array,
    Shape::Buffer,
    Shape::View,
    Shape::Unit,
    Shape::Gone,
    Shape::Function,
    Shape::Scope,
];

/// What a unit has before its code.
#[derive(Clone, Copy)]
pub(crate) enum UnitWord {
    /// The scope with the names at the top of the file, or the object that they go to.
    Names,
    /// How many of the names other files see. As long as there is one, the file stays.
    Seen,
}

/// The bytes of those words.
pub(crate) const UNIT_HEAD: usize = 2 * WORD;

/// Whether a range and its copy are both inside of so many places.
fn fits(from: &Range<usize>, to: usize, all: usize) -> bool {
    from.start <= from.end && from.end <= all && to <= all - (from.end - from.start)
}

/// An entry of the table: where the block is, in words from the first one, and what it is.
#[derive(Clone, Copy)]
struct Entry(u32);

impl Entry {
    const MARK: u32 = 1 << 20;
    const OWNED: u32 = 1 << 21;
    const FREE: Self = Self(0);

    fn new(at: u16, shape: Shape, detail: u8) -> Self {
        Self(at as u32 | (shape as u32) << 16 | (detail as u32) << 24)
    }

    /// In a free entry, the next free one.
    fn at(self) -> u16 {
        self.0 as u16
    }

    fn move_to(self, at: u16) -> Self {
        Self(self.0 & !0xffff | at as u32)
    }

    fn is(self, shape: Shape) -> bool {
        self.0 >> 16 & 0xf == shape as u32
    }

    fn shape(self) -> Shape {
        SHAPES.get((self.0 >> 16 & 0xf) as usize).copied().unwrap_or(Shape::Free)
    }

    /// The unused bytes at the end of a text or a buffer, or the kind of the elements of a view.
    fn detail(self) -> u8 {
        (self.0 >> 24) as u8
    }

    fn has(self, flag: u32) -> bool {
        self.0 & flag != 0
    }
}

/// No block, in a free list and in the head of a dead block.
const NONE: u16 = u16::MAX;
/// The size of a word, and of the head of a block: whose block it is, and how many words follow.
pub(crate) const WORD: usize = 4;
/// How many bytes, and how many words, are copied or filled in the time of one [`Memory::add_work`].
const COPIED: usize = 16;
const COPIED_WORDS: usize = COPIED / WORD;
/// The words that the stack has left when a step begins and after every allocation, so that it can put its values there
/// without asking.
pub(crate) const HEADROOM: usize = 8;
/// The places that the table has free after every collection. No step makes as many blocks.
const FEWEST_FREE: usize = 8;
/// Files that can be loaded at a time.
const UNITS: usize = 64;

/// What the collector keeps apart from the stack.
#[derive(Clone, Copy)]
pub(crate) enum Root {
    /// The object with the global names.
    Global,
    /// The value of the last statement, or what a function gave back to its host.
    Result,
    /// What the last run gave to the host.
    Returned,
    /// What the host made or read since the last run.
    Held,
    /// What the host asked to keep.
    Kept,
    /// The name that an error is about.
    Subject,
    /// The code of the file that was read last. Nothing else reaches it before it runs.
    File,
}

/// Every place in here is counted in words, but for what says that it is in bytes.
pub(crate) struct Memory<'m> {
    words: &'m mut [[u8; WORD]],
    /// Where the blocks start, which is the size of the table.
    base: usize,
    /// Where the blocks end.
    top: usize,
    /// The first free entry of the table.
    free: u16,
    /// The words on the stack.
    pub depth: usize,
    /// The blocks with the code of each file.
    units: [u16; UNITS],
    /// The unit that runs or is being made, and the byte where it starts.
    unit: u16,
    code: usize,
    roots: [Value; 7],
    /// How many blocks are [`Shape::Gone`].
    pub gone: usize,
    /// What was done since something began, in the small things that [`Self::add_work`] counts.
    work: Cell<u32>,
    /// The room that there was then.
    begun: usize,
    /// The words that there should have been then, if the last error is for want of them, and 0 for any other error.
    missing: Cell<usize>,
    fault: Cell<Fault>,
}

impl<'m> Memory<'m> {
    pub fn new(bytes: &'m mut [u8]) -> Self {
        let (words, _) = bytes.as_chunks_mut();
        // A block is found by a number of 16 bits, in words.
        let size = words.len().min(NONE as usize);
        let (words, _) = words.split_at_mut(size);
        Self {
            words,
            base: 0,
            top: 0,
            free: NONE,
            depth: 0,
            units: [NONE; UNITS],
            unit: NONE,
            code: 0,
            roots: [Value::UNDEFINED; 7],
            gone: 0,
            work: Cell::new(0),
            begun: 0,
            missing: Cell::new(0),
            fault: Cell::new(Fault::Memory),
        }
    }

    /// Says what went wrong, once for all who hand the error on.
    pub fn raise(&self, fault: Fault) -> Raised {
        self.fault.set(fault);
        self.missing.set(0);
        Raised
    }

    /// Something begins that is done whole, or given up and done again.
    pub fn begin(&mut self) {
        self.work.set(0);
        self.begun = self.room();
    }

    /// Gives up, because so many words more do not fit.
    fn lack(&self, words: usize) -> Raised {
        self.fault.set(Fault::Memory);
        self.missing.set((self.begun + words).saturating_sub(self.room()).max(1));
        Raised
    }

    /// Collects, if that is what the last error was for, and says whether what gave up fits now. The stack is as it was when
    /// that began. If it can, it leaves room for `most` words, for what gives up only once.
    pub fn make_room(&mut self, most: usize) -> bool {
        let missing = self.missing.replace(0);
        if missing > 0 {
            self.collect_for(missing.max(most));
        }
        missing > 0 && self.room() >= missing
    }

    /// What was done since [`Self::begin`].
    pub fn work(&self) -> u32 {
        self.work.get()
    }

    pub fn fault(&self) -> Fault {
        self.fault.get()
    }

    /// Counts what a step does for longer than most steps take, so that whoever runs the script knows. One is a word that
    /// is looked at, a field that is compared, or some bytes that are read: up to about 75 instructions of the chip.
    pub fn add_work(&self, work: usize) {
        self.work.set(self.work.get().saturating_add(work as u32));
    }

    fn word(&self, at: usize) -> u32 {
        self.words.get(at).map_or(0, |word| u32::from_le_bytes(*word))
    }

    /// The value in a word that [`Self::span`] gave the place of.
    pub fn value(&self, at: usize) -> Value {
        Value::from_bits(self.word(at))
    }

    fn set_word(&mut self, at: usize, word: u32) {
        if let Some(place) = self.words.get_mut(at) {
            *place = word.to_le_bytes();
        }
    }

    pub fn root(&self, root: Root) -> Value {
        self.roots[root as usize]
    }

    pub fn set_root(&mut self, root: Root, value: Value) {
        self.roots[root as usize] = value;
    }

    // One block.

    fn entry(&self, block: u16) -> Entry {
        Entry(self.word(block as usize))
    }

    fn set_entry(&mut self, block: u16, entry: Entry) {
        self.set_word(block as usize, entry.0);
    }

    /// Where the head of a block is.
    fn head(&self, block: u16) -> usize {
        self.base + self.entry(block).at() as usize
    }

    pub fn shape(&self, block: u16) -> Shape {
        self.entry(block).shape()
    }

    pub fn detail(&self, block: u16) -> u8 {
        self.entry(block).detail()
    }

    pub fn set_detail(&mut self, block: u16, detail: u8) {
        let entry = self.entry(block);
        self.set_entry(block, Entry(entry.0 & 0x00ff_ffff | (detail as u32) << 24));
    }

    /// Whoever made this object has to hear when nobody reaches it any more.
    pub fn set_owned(&mut self, block: u16) {
        let entry = self.entry(block);
        self.set_entry(block, Entry(entry.0 | Entry::OWNED));
    }

    /// The values in a block.
    pub fn values(&self, block: u16) -> &[[u8; WORD]] {
        let start = self.head(block) + 1;
        self.words.get(start..start + self.words(block)).unwrap_or_default()
    }

    /// Empties the places of a block that holds values, up to its end.
    pub fn clear(&mut self, block: u16, places: Range<usize>) {
        self.add_work(places.len() / COPIED_WORDS);
        self.fill(self.head(block) + 1 + places.start, places.len(), Value::EMPTY.to_bits());
    }

    /// The words of a block.
    pub fn words(&self, block: u16) -> usize {
        (self.word(self.head(block)) >> 16) as usize
    }

    pub fn get(&self, block: u16, index: usize) -> Value {
        Value::from_bits(self.word(self.head(block) + 1 + index))
    }

    pub fn set(&mut self, block: u16, index: usize, value: Value) {
        self.set_word(self.head(block) + 1 + index, value.to_bits());
    }

    /// What a [`Shape::Number`] holds. A list can have thousands of them, so this looks the block up once.
    pub fn number(&self, block: u16) -> Option<f64> {
        let entry = self.entry(block);
        if !entry.is(Shape::Number) {
            return None;
        }
        let at = self.base + entry.at() as usize + 1;
        Some(f64::from_bits(self.word(at) as u64 | (self.word(at + 1) as u64) << 32))
    }

    /// Where the bytes of a text or a buffer are, in bytes, as is every place from here on up to the stack.
    pub fn span(&self, block: u16) -> Range<usize> {
        let start = (self.head(block) + 1) * WORD;
        start..start + (self.words(block) * WORD).saturating_sub(self.detail(block) as usize)
    }

    pub fn bytes(&self, block: u16) -> &[u8] {
        self.at(self.span(block))
    }

    pub fn bytes_mut(&mut self, block: u16) -> &mut [u8] {
        let span = self.span(block);
        self.words.as_flattened_mut().get_mut(span).unwrap_or_default()
    }

    pub fn at(&self, span: Range<usize>) -> &[u8] {
        self.words.as_flattened().get(span).unwrap_or_default()
    }

    pub fn copy(&mut self, from: Range<usize>, to: usize) {
        self.add_work(from.len() / COPIED);
        let bytes = self.words.as_flattened_mut();
        if fits(&from, to, bytes.len()) {
            bytes.copy_within(from, to);
        }
    }

    pub fn set_byte(&mut self, at: usize, byte: u8) {
        if let Some(place) = self.words.as_flattened_mut().get_mut(at) {
            *place = byte;
        }
    }

    pub fn write(&mut self, at: usize, bytes: &[u8]) {
        let rest = self.words.as_flattened_mut().get_mut(at..).unwrap_or_default();
        if let Some(place) = rest.get_mut(..bytes.len()) {
            place.copy_from_slice(bytes);
        }
    }

    // The code that runs.

    /// A place for the code of one more file. The unit is the one in use after this.
    pub fn add_unit(&mut self, bytes: usize) -> Result<u8, Raised> {
        let Some(unit) = self.units.iter().position(|&unit| unit == NONE) else {
            // A collection may find one that nobody uses.
            self.lack(HEADROOM);
            self.fault.set(Fault::TooManyFiles);
            return Err(Raised);
        };
        let block = self.allocate(Shape::Unit, bytes)?;
        self.units[unit] = block;
        self.use_unit(unit as u8);
        Ok(unit as u8)
    }

    /// The file that is in a place for one, if there is any.
    pub fn next_unit(&self, first: u8) -> Option<u8> {
        (first..UNITS as u8).find(|&unit| self.unit_block(unit) != NONE)
    }

    pub fn unit_word(&self, unit: u8, word: UnitWord) -> Value {
        self.get(self.unit_block(unit), word as usize)
    }

    pub fn set_unit_word(&mut self, unit: u8, word: UnitWord, value: Value) {
        self.set(self.unit_block(unit), word as usize, value);
    }

    fn unit_block(&self, unit: u8) -> u16 {
        self.units.get(unit as usize).copied().unwrap_or(NONE)
    }

    pub fn use_unit(&mut self, unit: u8) {
        self.unit = self.unit_block(unit);
        self.settle();
    }

    /// Finds the code again after blocks moved.
    fn settle(&mut self) {
        if self.unit != NONE {
            self.code = self.start(self.unit);
        }
    }

    fn start(&self, block: u16) -> usize {
        (self.head(block) + 1) * WORD
    }

    /// Where a unit starts.
    pub fn unit_start(&self, unit: u8) -> usize {
        self.start(self.unit_block(unit))
    }

    pub fn code_byte(&self, at: usize) -> u8 {
        self.words.as_flattened().get(self.code + at).copied().unwrap_or(0)
    }

    pub fn code_half(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.code_byte(at), self.code_byte(at + 1)])
    }

    pub fn code(&self, at: usize, length: usize) -> &[u8] {
        self.at(self.code + at..self.code + at + length)
    }

    /// The next bytes of the code that is being made, which starts with `length` bytes.
    pub fn extend_code(&mut self, length: usize, bytes: &[u8]) -> Result<(), Raised> {
        let end = length + bytes.len();
        if end > self.words(self.unit) * WORD {
            self.resize(self.unit, end.div_ceil(WORD), 0)?;
        }
        self.set_code(length, bytes);
        Ok(())
    }

    /// The code is this long and does not grow any more.
    pub fn close_code(&mut self, length: usize) -> Result<(), Raised> {
        self.resize(self.unit, length.div_ceil(WORD), 0)
    }

    pub fn set_code(&mut self, at: usize, bytes: &[u8]) {
        self.write(self.code + at, bytes);
    }

    // The stack.

    /// Whether so many words more fit on the stack.
    pub fn need(&self, words: usize) -> Result<(), Raised> {
        if self.room() < words { Err(self.lack(words)) } else { Ok(()) }
    }

    /// All the bytes that the script has.
    pub fn size(&self) -> usize {
        self.words.len() * WORD
    }

    /// The words between the blocks and the stack.
    pub fn room(&self) -> usize {
        self.words.len().saturating_sub(self.top + self.depth)
    }

    fn place(&self, index: usize) -> usize {
        self.words.len().wrapping_sub(index + 1)
    }

    /// There is a place for it: [`HEADROOM`], or what the caller asked for with [`Self::need`].
    pub fn push(&mut self, value: Value) {
        self.set_word(self.place(self.depth), value.to_bits());
        self.depth += 1;
    }

    pub fn pop(&mut self) -> Value {
        self.depth = self.depth.saturating_sub(1);
        self.stack(self.depth)
    }

    pub fn stack(&self, index: usize) -> Value {
        Value::from_bits(self.word(self.place(index)))
    }

    /// Some words of the stack, from the last one that was pushed to the first.
    pub fn stacked(&self, places: Range<usize>) -> &[[u8; WORD]] {
        let all = self.words.len();
        self.words.get(all.saturating_sub(places.end)..all - places.start.min(all)).unwrap_or_default()
    }

    pub fn set_stack(&mut self, index: usize, value: Value) {
        self.set_word(self.place(index), value.to_bits());
    }

    // Making and changing blocks.

    /// A new block of so many bytes: zeros, or [`Value::EMPTY`] where it holds values.
    pub fn allocate(&mut self, shape: Shape, bytes: usize) -> Result<u16, Raised> {
        let words = bytes.div_ceil(WORD);
        if words > self.words.len() {
            return Err(self.raise(Fault::Memory));
        }
        let needed = words + 1 + HEADROOM;
        if self.room() < needed || self.free == NONE {
            return Err(self.lack(needed));
        }
        let block = self.free;
        self.free = self.entry(block).at();
        self.set_entry(block, Entry::new((self.top - self.base) as u16, shape, (words * WORD - bytes) as u8));
        self.set_word(self.top, block as u32 | (words as u32) << 16);
        let is_values = matches!(shape, Shape::Object | Shape::Array | Shape::Scope | Shape::Function);
        self.fill(self.top + 1, words, if is_values { Value::EMPTY.to_bits() } else { 0 });
        self.add_work(words / COPIED_WORDS);
        self.top += words + 1;
        Ok(block)
    }

    fn fill(&mut self, at: usize, words: usize, word: u32) {
        if let Some(place) = self.words.get_mut(at..at + words) {
            place.fill(word.to_le_bytes());
        }
    }

    fn shift(&mut self, from: Range<usize>, to: usize) {
        self.add_work(from.len() / COPIED_WORDS);
        if fits(&from, to, self.words.len()) {
            self.words.copy_within(from, to);
        }
    }

    fn release(&mut self, block: u16) {
        self.set_entry(block, Entry::new(self.free, Shape::Free, 0));
        self.free = block;
    }

    /// Changes the size of a block to so many words. What it had stays, as far as it fits, and the rest is
    /// [`Value::EMPTY`].
    ///
    /// One that grows gets an even number of `spare` words more, so that it does not have to grow again soon. When memory is
    /// short it is a small part of what is left.
    pub fn resize(&mut self, block: u16, mut words: usize, spare: usize) -> Result<(), Raised> {
        let old = self.words(block);
        if words > old {
            if words > self.words.len() {
                return Err(self.raise(Fault::Memory));
            }
            // Next to the free part it grows where it is, and anywhere else it moves there.
            let is_last = self.head(block) + old + 1 == self.top;
            let needed = HEADROOM + if is_last { words - old } else { words + 1 };
            let left = self.room().checked_sub(needed).ok_or_else(|| self.lack(needed))?;
            words += if left < spare { left / 16 * 2 } else { spare };
            if !is_last {
                let from = self.head(block);
                let to = self.top;
                self.shift(from..from + old + 1, to);
                self.set_word(from, NONE as u32 | (old as u32) << 16);
                self.set_entry(block, self.entry(block).move_to((to - self.base) as u16));
                self.settle();
            }
            let at = self.head(block) + 1;
            self.top = at + words;
            self.fill(at + old, words - old, Value::EMPTY.to_bits());
        } else if words < old {
            // What is left over is a dead block of its own.
            self.set_word(self.head(block) + words + 1, NONE as u32 | ((old - words - 1) as u32) << 16);
        }
        self.set_word(self.head(block), block as u32 | (words as u32) << 16);
        Ok(())
    }

    // The collector.

    pub fn collect(&mut self) {
        self.collect_for(HEADROOM);
    }

    /// Marks what the stack and the roots reach, slides it together over the rest, and fits the table to it. The table
    /// leaves so many words free, if there are any.
    fn collect_for(&mut self, needed: usize) {
        // The blocks that are marked and not looked into yet. Each has the next one in the place of its own number, so
        // no depth of objects in objects takes memory here.
        let mut grey = NONE;
        for index in 0..self.depth {
            self.mark(self.stack(index), &mut grey);
        }
        for root in self.roots {
            self.mark(root, &mut grey);
        }
        if self.unit != NONE {
            self.mark(Value::block(self.unit), &mut grey);
        }
        for unit in 0..UNITS as u8 {
            let block = self.unit_block(unit);
            if block != NONE && self.unit_word(unit, UnitWord::Seen).as_int().is_some_and(|seen| seen > 0) {
                self.mark(Value::block(block), &mut grey);
            }
        }
        self.add_work(self.depth + UNITS);
        while grey != NONE {
            let block = grey;
            let head = self.head(block);
            let words = self.word(head) >> 16;
            grey = self.word(head) as u16;
            self.set_word(head, block as u32 | words << 16);
            let words = match self.shape(block) {
                Shape::Object | Shape::Array | Shape::View | Shape::Function | Shape::Scope => words as usize,
                Shape::Unit => 1,
                _ => 0,
            };
            if words > 0 {
                self.add_work(words);
                // Nothing moves while it looks, so it finds the block once and not for each word.
                for at in head + 1..head + 1 + words {
                    let value = Value::from_bits(self.word(at));
                    if value.is_in_memory() {
                        self.mark(value, &mut grey);
                    }
                }
            }
        }
        self.slide();
        self.fit_table(needed);
        self.settle();
    }

    fn mark(&mut self, value: Value, grey: &mut u16) {
        let block = match (value.as_block(), value.as_spot()) {
            (Some(block), _) => block,
            (_, Some(spot)) => self.unit_block(spot.unit),
            _ => return,
        };
        let entry = self.entry(block);
        if block as usize >= self.base || entry.has(Entry::MARK) || entry.is(Shape::Free) {
            return;
        }
        self.set_entry(block, Entry(entry.0 | Entry::MARK));
        let head = self.head(block);
        self.set_word(head, *grey as u32 | self.word(head) & 0xffff_0000);
        *grey = block;
    }

    fn slide(&mut self) {
        let mut from = self.base;
        let mut to = self.base;
        while from < self.top {
            let head = self.word(from);
            let size = (head >> 16) as usize + 1;
            let block = head as u16;
            self.add_work(2);
            if block != NONE {
                let mut entry = self.entry(block);
                if !entry.has(Entry::MARK) && entry.has(Entry::OWNED) {
                    entry = Entry(entry.0 & 0xff00_ffff | (Shape::Gone as u32) << 16);
                    self.gone += 1;
                }
                if entry.has(Entry::MARK) || entry.shape() == Shape::Gone {
                    self.set_entry(block, Entry(entry.0 & !Entry::MARK).move_to((to - self.base) as u16));
                    if to != from {
                        self.shift(from..from + size, to);
                    }
                    to += size;
                } else {
                    if entry.shape() == Shape::Unit
                        && let Some(unit) = self.units.iter_mut().find(|unit| **unit == block)
                    {
                        *unit = NONE;
                    }
                    self.set_entry(block, Entry::FREE);
                }
            }
            from += size;
        }
        self.top = to;
    }

    /// Gives the table a place for every block and for some new ones, and moves the blocks to its end. It grows with what
    /// is in use, and never with what was thrown away: when its places run out, there is a collection first. A block keeps
    /// its number, so the table ends at the last one that is in use, and new blocks take the lowest numbers.
    fn fit_table(&mut self, needed: usize) {
        let (old, mut count, mut least) = (self.base, 0, 0);
        for block in 0..old {
            if !self.entry(block as u16).is(Shape::Free) {
                count += 1;
                least = block + 1;
            }
        }
        self.add_work(old);
        let used = self.top - old;
        let room = self.words.len().saturating_sub(least + used + self.depth);
        // The more there is to look at, the more blocks between two collections.
        let spare = (32 + used / 16).min(room.saturating_sub(needed) / 4).max(FEWEST_FREE).min(room);
        self.base = least.max(count + spare);
        if self.base != old {
            self.shift(old..self.top, self.base);
            self.top = self.base + used;
            self.fill(old, self.base.saturating_sub(old), Entry::FREE.0);
        }
        self.free = NONE;
        for block in (0..self.base as u16).rev() {
            if self.entry(block).is(Shape::Free) {
                self.release(block);
            }
        }
    }

    /// The next object that its host has to let go of.
    pub fn next_gone(&self) -> Option<u16> {
        (0..self.base as u16).find(|&block| self.shape(block) == Shape::Gone)
    }

    /// Forgets a block that [`Self::next_gone`] gave.
    pub fn forget(&mut self, block: u16) {
        let head = self.head(block);
        self.set_word(head, NONE as u32 | self.word(head) & 0xffff_0000);
        self.release(block);
        self.gone -= 1;
    }
}
