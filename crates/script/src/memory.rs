// SPDX-License-Identifier: GPL-3.0-only

//! The one block of memory that a script lives in.
//!
//! ```text
//! | its state, the roots, the files | table, a word for each block | blocks, side by side | free | stack, growing down |
//! ```
//!
//! A value names a block by its number, and the table says where the block is, counted from the first one. So a block can
//! move without anyone who holds it noticing: the [collector](crate::collector) slides every living block down over the dead
//! ones, and the free part is always one piece. And all of it can move, because no word in it is an address.
//!
//! The number stays for as long as the block lives, so the table can end no earlier than at the highest one in use. A
//! script that had thousands of values at the same time can leave a word for each of them behind, for as long as one of the
//! last is in use. What it threw away one after the other leaves nothing.
//!
//! # When there is no room
//!
//! A step that makes something new gives up when it does not fit. Then the collector works, in turns of its own, and the
//! step goes on after it: see [`Task`]. What a step made before it gave up is among the roots.
//!
//! What the host makes is done at once or not at all. It asks for room first.

use core::cell::Cell;
use core::ops::Range;

use crate::collector::Collection;
use crate::fault::{Fault, Raised};
use crate::library::{PART_COUNT, Part};
use crate::machine::NEW;
use crate::state::Words;
use crate::task::Task;
use crate::text::Letters;
use crate::value::Value;
use crate::word::Word;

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
    /// An object for its fields, and then bytes.
    Buffer,
    /// What sees a buffer: see [`View`](crate::view::View).
    View,
    /// The code of a file, behind the [scope or the object](UnitWord::Names) with the names at its top.
    Unit,
    /// An object that nobody reaches any more, and whose host has to hear of it. The next one is in its first word.
    Gone,
    /// Where its code is, the scope that it was made in, its `this` if it has that from there, and an object for its
    /// fields if it has some.
    Function,
    /// The scope around it, and the values of its names.
    Scope,
    /// What stands in the place of the value of a field that is not plain: the value or the getter, and the setter. What
    /// the field lets be done is the detail of the block. No script ever has one.
    Slot,
    /// Its description. The detail says whether it is the key of a `#name`: see [`Symbol`](crate::object::Symbol).
    Symbol,
    /// A number, a text, a boolean or a symbol that is an object, and an object for its fields if it has some. When it has
    /// a detail it is a [body](crate::bodies), and has a [`Shape::Frame`] in the place of that value.
    Boxed,
    /// A function that stands still, as it was on the stack: how far its frame is from its `this`, and the words from there.
    Frame,
    /// A `Map` or a `Set`: see [`keyed`](crate::keyed).
    Table,
}

const SHAPES: [Shape; 16] = [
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
    Shape::Slot,
    Shape::Symbol,
    Shape::Boxed,
    Shape::Frame,
    Shape::Table,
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
pub(crate) struct Entry(u32);

impl Entry {
    pub const MARK: u32 = 1 << 20;
    pub const OWNED: u32 = 1 << 21;
    /// A text with letters outside of ASCII, and one of bytes: see [`Letters`]. For an object the two are its
    /// [level](Memory::level).
    const WIDE: u32 = 1 << 22;
    const RAW: u32 = 1 << 23;
    const LEVEL: u32 = 22;
    pub const FREE: Self = Self(0);

    fn new(at: u16, shape: Shape, detail: u8) -> Self {
        Self(at as u32 | (shape as u32) << 16 | (detail as u32) << 24)
    }

    /// In a free entry, the next free one.
    fn at(self) -> u16 {
        self.0 as u16
    }

    pub fn move_to(self, at: u16) -> Self {
        Self(self.0 & !0xffff | at as u32)
    }

    pub fn into_gone(self) -> Self {
        Self(self.0 & 0xff00_ffff | (Shape::Gone as u32) << 16)
    }

    pub fn is(self, shape: Shape) -> bool {
        self.0 >> 16 & 0xf == shape as u32
    }

    pub fn shape(self) -> Shape {
        SHAPES.get((self.0 >> 16 & 0xf) as usize).copied().unwrap_or(Shape::Free)
    }

    /// The unused bytes at the end of a text or a buffer, or the kind of the elements of a view.
    fn detail(self) -> u8 {
        (self.0 >> 24) as u8
    }

    pub fn has(self, flag: u32) -> bool {
        self.0 & flag != 0
    }

    pub fn with(self, flag: u32) -> Self {
        Self(self.0 | flag)
    }

    pub fn without(self, flag: u32) -> Self {
        Self(self.0 & !flag)
    }
}

/// No block, in a list of blocks and in the head of a dead one.
pub(crate) const NONE: u16 = u16::MAX;
/// The size of a word, and of the head of a block: whose block it is, and how many words follow.
pub(crate) const WORD: usize = 4;
/// How many bytes, and how many words, are copied or filled in the time of one [`Task::add_work`].
pub(crate) const COPIED: usize = 16;
pub(crate) const COPIED_WORDS: usize = COPIED / WORD;
/// The words that are copied or filled in one piece.
pub(crate) const PIECE: usize = 256;
/// The words that the stack has left when a step begins and after every allocation, so that it can put its values there
/// without asking.
pub(crate) const HEADROOM: usize = 8;
/// The places that the table has free after every collection. No step makes as many blocks.
pub(crate) const FEWEST_FREE: usize = 8;
/// The words of an object before its fields.
pub(crate) const OBJECT_HEAD: usize = 1;
/// Files that can be loaded at a time.
pub(crate) const UNITS: usize = 64;

/// The words at the start of the memory: a mark, the state of the memory and that of the machine, what was wrong with the
/// last file, the [roots](Root), and the block of each file in half a word.
const MEMORY: usize = 1;
const MACHINE: usize = MEMORY + 34;
const WRONG: usize = MACHINE + NEW.len();
pub(crate) const ROOTS: usize = WRONG + WRONG_WORDS;
pub(crate) const WRONG_WORDS: usize = 5;
const FILES: usize = ROOTS + ROOT_COUNT;
/// Where the table starts.
pub(crate) const HEAD: usize = FILES + UNITS / 2;
/// The mark of a script that was put down. Its other half is the size of the memory in words.
const PUT_DOWN: u32 = 0x4f58 << 16;

/// What the collector keeps apart from the stack and the [`Task`].
#[derive(Clone, Copy)]
pub(crate) enum Root {
    /// The object with the global names.
    Global,
    /// The value of the last statement, or what a function gave back to its host.
    Result,
    /// What the last run gave to the host.
    Returned,
    /// What the host made or read since the script ran.
    Held,
    /// What the host asked to keep.
    Kept,
    /// The name that an error is about.
    Subject,
    /// The code of the file that was read last. Nothing else reaches it before it runs.
    File,
    /// The first and the last call of the host that waits for its turn, or [`Value::EMPTY`].
    FirstCall,
    LastCall,
    /// The same for what comes before any of those: what waits for a promise, or for `queueMicrotask`.
    FirstJob,
    LastJob,
    /// What the library wants called once there is no job left.
    Last,
    /// What was thrown, while it looks for who catches it, and when it ended the script.
    Thrown,
    /// Where that was, for what is no error and so does not know it itself.
    Trace,
    /// An object with what the script put on the functions and the prototypes of the engine: an object for each of them.
    /// The lists of the tagged templates that ran are there too.
    Changed,
    /// An object with the symbols that `Symbol.for` made.
    Symbols,
    /// The first [part](Self::part) of the library. The others are behind it.
    Library,
}

pub(crate) const ROOT_COUNT: usize = Root::Library as usize + PART_COUNT;

/// Why something did not come to its end.
pub(crate) enum End {
    /// Its turn is over. It goes on in the next one.
    Again,
    /// It needs so many words, which are not free.
    Lack(usize),
    Wrong(Fault),
}

/// How many places a table gets for new blocks, if `used` words are in use, `room` are free, and `needed` of those have to
/// stay so. The more there is to look at, the more blocks between two collections.
pub(crate) fn spare_places(places: usize, used: usize, room: usize, needed: usize) -> usize {
    (places + 24 + used / 16).min(room.saturating_sub(needed) / 4).max(places).min(room)
}

/// How much a script that was put down holds, in bytes: no less than that fits into a smaller block. What it does not reach any
/// more counts too.
pub fn held(block: &mut [u8]) -> usize {
    let Some(memory) = Memory::take_up(block) else { return block.len() };
    let held = memory.top + memory.depth + HEADROOM;
    memory.put_down();
    held * WORD
}

/// Gives a script that was put down in the first `old` bytes of this the first `new` ones, more or fewer. It says whether it
/// did: what the script [holds](held) has to fit, and to get fewer it may not be in the middle of a step.
pub fn resize(block: &mut [u8], old: usize, new: usize) -> bool {
    let (words, _) = block.as_chunks_mut();
    let (old, new, all) = (old / WORD, new / WORD, words.len().min(NONE as usize));
    let Some(mut memory) = words.get_mut(..old).and_then(|words| Memory::take_up(words.as_flattened_mut())) else {
        return false;
    };
    let (held, depth) = (memory.top + memory.depth + HEADROOM, memory.depth);
    let is_ready = memory.collection.is_over() && (new >= old || memory.task.is_at_rest());
    let fits = held <= new && new <= all && is_ready;
    // The next collection finds that the table has to be of another size too.
    memory.is_clean &= !fits;
    memory.put_down();
    if fits {
        words.copy_within(old - depth..old, new - depth);
        words[0] = (PUT_DOWN | new as u32).to_le_bytes();
    }
    fits
}

/// Every place in here is counted in words, but for what says that it is in bytes.
///
/// What is small comes first: see [`Machine`](crate::machine::Machine).
#[repr(C)]
pub(crate) struct Memory<'m> {
    words: &'m mut [[u8; WORD]],
    /// The words on the stack.
    pub depth: usize,
    /// Where the blocks start, which is the end of the table.
    pub base: usize,
    /// Where the blocks end.
    pub top: usize,
    /// The byte where the code of the unit starts.
    code: usize,
    /// How many entries of the table are free.
    pub spares: usize,
    /// The words on the stack when something began.
    begun: usize,
    /// The words that were missing, if the last error is for want of them, and 0 for any other error.
    missing: Cell<usize>,
    /// The unit that runs or is being made.
    pub unit: u16,
    /// The first free entry of the table.
    free: u16,
    /// The first block that is [`Shape::Gone`].
    pub gone: u16,
    /// Whether nothing was made or let go of since the last collection.
    pub is_clean: bool,
    fault: Cell<Fault>,
    pub task: Task,
    pub collection: Collection,
}

impl<'m> Memory<'m> {
    /// The memory of a new script, which has only its global object.
    pub fn new(bytes: &'m mut [u8]) -> Result<Self, Fault> {
        let mut memory = Self::over(bytes);
        if memory.words.len() < HEAD + HEADROOM {
            return Err(Fault::Memory);
        }
        memory.fill(0, HEAD, Value::UNDEFINED.to_bits());
        memory.fill(FILES, HEAD - FILES, u32::MAX);
        memory.fill(WRONG, ROOTS - WRONG, 0);
        for (index, word) in NEW.into_iter().enumerate() {
            memory.set_word(MACHINE + index, word);
        }
        for root in [Root::FirstCall, Root::LastCall, Root::FirstJob, Root::LastJob] {
            memory.set_root(root, Value::EMPTY);
        }
        let places = spare_places(FEWEST_FREE, 0, memory.room(), HEADROOM);
        (memory.base, memory.top) = (HEAD + places, HEAD + places);
        (0..places as u16).rev().for_each(|block| memory.release(block));
        memory.begin_whole();
        let global = memory.new_object(Value::prototype(Word::Object)).map_err(|Raised| Fault::Memory)?;
        memory.set_root(Root::Global, global);
        memory.task.end();
        Ok(memory)
    }

    /// The memory of a script that was put down, if there is one.
    pub fn take_up(bytes: &'m mut [u8]) -> Option<Self> {
        let mut memory = Self::over(bytes);
        if memory.word(0) != PUT_DOWN | memory.words.len() as u32 {
            return None;
        }
        memory.carry(false);
        // If this one is not put down, what is in the memory is worth nothing.
        memory.set_word(0, 0);
        Some(memory)
    }

    pub fn put_down(mut self) -> &'m mut [u8] {
        self.carry(true);
        self.set_word(0, PUT_DOWN | self.words.len() as u32);
        self.words.as_flattened_mut()
    }

    fn over(bytes: &'m mut [u8]) -> Self {
        let (words, _) = bytes.as_chunks_mut();
        // A block is found by a number of 16 bits, in words.
        let size = words.len().min(NONE as usize);
        let (words, _) = words.split_at_mut(size);
        Self {
            words,
            base: HEAD,
            top: HEAD,
            free: NONE,
            spares: 0,
            depth: 0,
            gone: NONE,
            collection: Collection::new(),
            is_clean: false,
            task: Task::new(),
            unit: NONE,
            code: 0,
            begun: 0,
            missing: Cell::new(0),
            fault: Cell::new(Fault::Memory),
        }
    }

    fn carry(&mut self, is_written: bool) {
        let mut words = Words::new(self.words.get_mut(MEMORY..MACHINE).unwrap_or_default(), is_written);
        words.size(&mut self.base);
        words.size(&mut self.top);
        words.half(&mut self.free);
        words.size(&mut self.spares);
        words.size(&mut self.depth);
        words.half(&mut self.gone);
        words.is(&mut self.is_clean);
        self.task.carry(&mut words);
        self.collection.carry(&mut words);
    }

    /// Where the state of the machine is.
    pub fn machine(&mut self, is_written: bool) -> Words<'_> {
        Words::new(self.words.get_mut(MACHINE..WRONG).unwrap_or_default(), is_written)
    }

    /// Where it is written down what was wrong with the last file.
    pub fn wrong(&mut self, is_written: bool) -> Words<'_> {
        Words::new(self.words.get_mut(WRONG..ROOTS).unwrap_or_default(), is_written)
    }

    /// The words of that.
    pub fn wrong_words(&self) -> [[u8; WORD]; WRONG_WORDS] {
        self.words.get(WRONG..ROOTS).and_then(|words| words.try_into().ok()).unwrap_or_default()
    }

    /// The bytes of those from one on.
    pub fn wrong_bytes(&self, word: usize) -> &[u8] {
        self.words.get(WRONG + word..ROOTS).unwrap_or_default().as_flattened()
    }

    /// Nothing is wrong with it any more.
    pub fn forget_wrong(&mut self) {
        self.set_word(WRONG, 0);
    }

    /// Says what went wrong, once for all who hand the error on.
    pub fn raise(&self, fault: Fault) -> Raised {
        self.fault.set(fault);
        self.missing.set(0);
        Raised
    }

    /// A turn of a step begins.
    #[inline(always)]
    pub fn begin(&mut self) {
        self.begun = self.depth;
        self.task.begin();
    }

    /// Something begins for the host, which is done in one go or not at all.
    pub fn begin_whole(&mut self) {
        self.begun = self.depth;
        self.task.begin_whole();
        self.is_clean = false;
    }

    /// It is done, or left as if it never began.
    pub fn end_whole<T>(&mut self, result: Result<T, Raised>) -> Result<T, Fault> {
        let result = result.map_err(|Raised| match self.end() {
            End::Wrong(fault) => fault,
            End::Lack(_) | End::Again => Fault::Memory,
        });
        self.task.end();
        self.depth = self.begun;
        result
    }

    /// Gives up, because so many words more do not fit.
    pub fn lack(&self, words: usize) -> Raised {
        self.fault.set(Fault::Memory);
        // The step puts its values on the stack again before it comes back here.
        self.missing.set((words + self.depth.saturating_sub(self.begun)).max(1));
        Raised
    }

    /// Why the last thing gave up.
    pub fn end(&self) -> End {
        match self.missing.get() {
            _ if self.task.is_again() => End::Again,
            0 => End::Wrong(self.fault.get()),
            words => End::Lack(words),
        }
    }

    /// What was done since something began.
    pub fn work(&self) -> u32 {
        self.task.work()
    }

    pub fn fault(&self) -> Fault {
        self.fault.get()
    }

    pub fn add_work(&self, work: usize) {
        self.task.add_work(work);
    }

    #[inline(never)]
    pub fn word(&self, at: usize) -> u32 {
        self.words.get(at).map_or(0, |word| u32::from_le_bytes(*word))
    }

    /// The value in a word that [`Self::span`] gave the place of.
    pub fn value(&self, at: usize) -> Value {
        Value::from_bits(self.word(at))
    }

    #[inline(never)]
    pub fn set_word(&mut self, at: usize, word: u32) {
        if let Some(place) = self.words.get_mut(at) {
            *place = word.to_le_bytes();
        }
    }

    pub fn root(&self, root: Root) -> Value {
        self.value(ROOTS + root as usize)
    }

    #[inline(never)]
    pub fn set_root(&mut self, root: Root, value: Value) {
        self.set_word(ROOTS + root as usize, value.to_bits());
    }

    /// What there is of a part of the library: `undefined` when there is no such file, [`Value::EMPTY`] when nobody needed it
    /// yet, and then the function that the file is.
    pub fn part(&self, part: Part) -> Value {
        self.value(ROOTS + Root::Library as usize + part as usize)
    }

    pub fn set_part(&mut self, part: Part, value: Value) {
        self.set_word(ROOTS + Root::Library as usize + part as usize, value.to_bits());
    }

    // One block.

    pub fn entry(&self, block: u16) -> Entry {
        Entry(self.word(HEAD + block as usize))
    }

    pub fn set_entry(&mut self, block: u16, entry: Entry) {
        self.set_word(HEAD + block as usize, entry.0);
    }

    /// Where the head of a block is.
    pub fn head(&self, block: u16) -> usize {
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

    pub fn letters(&self, block: u16) -> Letters {
        let entry = self.entry(block);
        match (entry.has(Entry::WIDE), entry.has(Entry::RAW)) {
            (true, _) => Letters::Wide,
            (_, true) => Letters::Raw,
            _ => Letters::Ascii,
        }
    }

    /// What a new text is.
    pub fn set_letters(&mut self, block: u16, letters: Letters) {
        let flag = match letters {
            Letters::Ascii => return,
            Letters::Wide => Entry::WIDE,
            Letters::Raw => Entry::RAW,
        };
        let entry = self.entry(block);
        self.set_entry(block, entry.with(flag));
    }

    /// How closed an object is: 0 for one that takes new fields, and then `Object.preventExtensions`, `seal` and `freeze`.
    pub fn level(&self, block: u16) -> u8 {
        (self.entry(block).0 >> Entry::LEVEL & 3) as u8
    }

    /// It never gets lower.
    pub fn raise_level(&mut self, block: u16, level: u8) {
        let level = self.level(block).max(level & 3) as u32;
        let entry = self.entry(block);
        self.set_entry(block, entry.without(3 << Entry::LEVEL).with(level << Entry::LEVEL));
    }

    /// Whoever made this object has to hear when nobody reaches it any more.
    pub fn set_owned(&mut self, block: u16) {
        let entry = self.entry(block);
        self.set_entry(block, entry.with(Entry::OWNED));
    }

    /// The values in a block.
    pub fn values(&self, block: u16) -> &[[u8; WORD]] {
        let start = self.head(block) + 1;
        self.words.get(start..start + self.words(block)).unwrap_or_default()
    }

    /// Empties the places of a block that holds values, up to its end.
    pub fn clear(&mut self, block: u16, places: Range<usize>) -> Result<(), Raised> {
        let start = self.head(block) + 1 + places.start;
        while let Some(piece) = self.task.piece(places.len(), PIECE)? {
            self.fill(start + piece.start, piece.len(), Value::EMPTY.to_bits());
        }
        Ok(())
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
        let (start, end) = (self.start(block), self.start(block) + self.words(block) * WORD);
        let head = if self.shape(block) == Shape::Buffer { WORD } else { 0 };
        start + head..end.saturating_sub(self.detail(block) as usize).max(start + head)
    }

    pub fn bytes(&self, block: u16) -> &[u8] {
        self.at(self.span(block))
    }

    pub fn bytes_mut(&mut self, block: u16) -> &mut [u8] {
        let span = self.span(block);
        self.words.as_flattened_mut().get_mut(span).unwrap_or_default()
    }

    /// The bytes of two places, and those of a third one to write in.
    pub fn three(&mut self, one: Range<usize>, two: Range<usize>, three: Range<usize>) -> [&mut [u8]; 3] {
        let bytes = self.words.as_flattened_mut();
        bytes.get_disjoint_mut([one, two, three]).unwrap_or([&mut [], &mut [], &mut []])
    }

    pub fn byte_at(&self, at: usize) -> u8 {
        self.words.as_flattened().get(at).copied().unwrap_or(0)
    }

    pub fn at(&self, span: Range<usize>) -> &[u8] {
        self.words.as_flattened().get(span).unwrap_or_default()
    }

    /// Copies some bytes, also to a place that they are in.
    pub fn copy(&mut self, from: Range<usize>, to: usize) -> Result<(), Raised> {
        let length = from.len();
        while let Some(piece) = self.task.piece(length, PIECE * WORD)? {
            // What it writes over was copied before.
            let piece = if to > from.start { length - piece.end..length - piece.start } else { piece };
            self.copy_piece(from.start + piece.start..from.start + piece.end, to + piece.start);
        }
        Ok(())
    }

    /// The same for a few of them.
    pub fn copy_piece(&mut self, from: Range<usize>, to: usize) {
        self.add_work(from.len() / COPIED);
        let bytes = self.words.as_flattened_mut();
        if fits(&from, to, bytes.len()) {
            bytes.copy_within(from, to);
        }
    }

    /// Writes the first bytes of a new block.
    pub fn write_block(&mut self, block: u16, bytes: &[u8]) {
        self.write(self.span(block).start, bytes);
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
        let Some(unit) = (0..UNITS as u8).find(|&unit| self.unit_block(unit) == NONE) else {
            return Err(self.raise(Fault::TooManyFiles));
        };
        let block = self.allocate(Shape::Unit, bytes)?;
        self.set_unit_block(unit, block);
        self.use_unit(unit);
        Ok(unit)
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

    pub fn unit_block(&self, unit: u8) -> u16 {
        if unit as usize >= UNITS {
            return NONE;
        }
        (self.word(FILES + unit as usize / 2) >> (unit % 2 * 16)) as u16
    }

    pub fn is_unit(&self, unit: u8) -> bool {
        self.unit_block(unit) != NONE
    }

    pub fn set_unit_block(&mut self, unit: u8, block: u16) {
        let (at, shift) = (FILES + unit as usize / 2, unit % 2 * 16);
        self.set_word(at, self.word(at) & !(0xffff << shift) | (block as u32) << shift);
    }

    pub fn use_unit(&mut self, unit: u8) {
        self.unit = self.unit_block(unit);
        self.settle();
    }

    /// Finds the code again after blocks moved.
    pub fn settle(&mut self) {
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
        self.byte_at(self.code + at)
    }

    pub fn code_half(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.code_byte(at), self.code_byte(at + 1)])
    }

    pub fn code(&self, at: usize, length: usize) -> &[u8] {
        self.at(self.code + at..self.code + at + length)
    }

    /// The next bytes of the code that is being made, which starts with `length` bytes. It is the last block.
    pub fn extend_code(&mut self, length: usize, bytes: &[u8]) -> Result<(), Raised> {
        let (old, words) = (self.words(self.unit), (length + bytes.len()).div_ceil(WORD));
        if words > old {
            if self.room() < HEADROOM + words - old {
                return Err(self.raise(Fault::Memory));
            }
            self.top += words - old;
            self.set_words(self.unit, words);
        }
        self.set_code(length, bytes);
        Ok(())
    }

    /// The code is this long and does not grow any more.
    pub fn close_code(&mut self, length: usize) {
        let words = length.div_ceil(WORD);
        self.top = self.head(self.unit) + 1 + words;
        self.set_words(self.unit, words);
    }

    fn set_words(&mut self, block: u16, words: usize) {
        self.set_word(self.head(block), block as u32 | (words as u32) << 16);
    }

    pub fn set_code(&mut self, at: usize, bytes: &[u8]) {
        self.write(self.code + at, bytes);
    }

    // The stack.

    /// Whether so many words more fit on the stack.
    pub fn need(&self, words: usize) -> Result<(), Raised> {
        if self.room() < words { Err(self.lack(words)) } else { Ok(()) }
    }

    /// Whether the table has places for the few things that a function of the host makes without asking.
    pub fn need_places(&self) -> Result<(), Raised> {
        if self.spares < FEWEST_FREE { Err(self.lack(HEADROOM)) } else { Ok(()) }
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

    #[inline(never)]
    pub fn set_stack(&mut self, index: usize, value: Value) {
        self.set_word(self.place(index), value.to_bits());
    }

    // Making and changing blocks.

    /// A new block of so many bytes: zeros, or [`Value::EMPTY`] where it holds values.
    pub fn allocate(&mut self, shape: Shape, bytes: usize) -> Result<u16, Raised> {
        if let Some(block) = self.task.finished() {
            return Ok(block.as_block().unwrap_or(NONE));
        }
        let words = bytes.div_ceil(WORD);
        let block = match self.task.started().as_block() {
            Some(block) => block,
            None => {
                let block = self.take_block(shape, bytes, words)?;
                self.task.start(Value::block(block));
                block
            }
        };
        let is_values = matches!(
            shape,
            Shape::Object
                | Shape::Array
                | Shape::Scope
                | Shape::Function
                | Shape::Slot
                | Shape::Symbol
                | Shape::Boxed
                | Shape::Frame
                | Shape::Table
                | Shape::View
        );
        let filler = if is_values { Value::EMPTY.to_bits() } else { 0 };
        while let Some(piece) = self.task.piece(words, PIECE)? {
            self.fill(self.head(block) + 1 + piece.start, piece.len(), filler);
        }
        Ok(block)
    }

    pub fn new_object(&mut self, parent: Value) -> Result<Value, Raised> {
        let block = self.allocate(Shape::Object, (OBJECT_HEAD + 4) * WORD)?;
        self.set(block, 0, parent);
        Ok(Value::block(block))
    }

    fn take_block(&mut self, shape: Shape, bytes: usize, words: usize) -> Result<u16, Raised> {
        if words > self.words.len() {
            return Err(self.raise(Fault::Memory));
        }
        let needed = words + 1 + HEADROOM;
        if self.room() < needed || self.free == NONE {
            return Err(self.lack(needed));
        }
        let block = self.free;
        self.free = self.entry(block).at();
        self.spares -= 1;
        self.set_entry(block, Entry::new((self.top - self.base) as u16, shape, (words * WORD - bytes) as u8));
        self.set_words(block, words);
        self.top += words + 1;
        Ok(block)
    }

    fn fill(&mut self, at: usize, words: usize, word: u32) {
        self.add_work(words / COPIED_WORDS);
        if let Some(place) = self.words.get_mut(at..at + words) {
            place.fill(word.to_le_bytes());
        }
    }

    pub fn shift(&mut self, from: Range<usize>, to: usize) {
        self.add_work(from.len() / COPIED_WORDS);
        if fits(&from, to, self.words.len()) {
            self.words.copy_within(from, to);
        }
    }

    pub fn release(&mut self, block: u16) {
        self.set_entry(block, Entry::new(self.free, Shape::Free, 0));
        self.free = block;
        self.spares += 1;
    }

    /// Whoever calls it releases every free block after this.
    pub fn forget_free(&mut self) {
        (self.free, self.spares) = (NONE, 0);
    }

    /// Sees to it that a block has so many words. What it had stays, and the rest is [`Value::EMPTY`].
    ///
    /// One that grows gets an even number of `spare` words more, so that it does not have to grow again soon. When memory is
    /// short it is a small part of what is left.
    pub fn grow(&mut self, block: u16, mut words: usize, spare: usize) -> Result<(), Raised> {
        if self.task.finished().is_some() {
            return Ok(());
        }
        let old = self.words(block);
        if words <= old {
            self.task.finish(Value::EMPTY);
            return Ok(());
        }
        if words > self.words.len() {
            return Err(self.raise(Fault::Memory));
        }
        // Next to the free part it grows where it is, and anywhere else it moves there.
        let from = self.head(block);
        let is_last = from + old + 1 == self.top;
        let needed = HEADROOM + if is_last { words - old } else { words + 1 };
        let left = self.room().checked_sub(needed).ok_or_else(|| self.lack(needed))?;
        words += if left < spare { left / 16 * 2 } else { spare };
        let to = if is_last { from } else { self.top };
        // The block is where it was until all of it is there.
        let first = if is_last { old + 1 } else { 0 };
        while let Some(piece) = self.task.piece(words + 1 - first, PIECE)? {
            let (start, end) = (first + piece.start, first + piece.end);
            let kept = end.min(old + 1);
            if start < kept {
                self.shift(from + start..from + kept, to + start);
            }
            let new = start.max(old + 1);
            if new < end {
                self.fill(to + new, end - new, Value::EMPTY.to_bits());
            }
        }
        if !is_last {
            self.set_word(from, NONE as u32 | (old as u32) << 16);
            self.set_entry(block, self.entry(block).move_to((to - self.base) as u16));
            self.settle();
        }
        self.set_words(block, words);
        self.top = to + words + 1;
        Ok(())
    }

    /// Takes the next object off the list of those that their host has to let go of: its class and its number.
    pub fn take_gone(&mut self) -> Option<(Value, Value)> {
        let block = self.gone;
        if block == NONE {
            return None;
        }
        self.gone = self.get(block, 0).as_block().unwrap_or(NONE);
        let object = (self.get(block, 1), self.get(block, 2));
        let head = self.head(block);
        self.set_word(head, NONE as u32 | self.word(head) & 0xffff_0000);
        self.release(block);
        self.is_clean = false;
        Some(object)
    }
}
