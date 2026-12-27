// SPDX-License-Identifier: GPL-3.0-only

//! `Map`, `Set`, `WeakMap` and `WeakSet`: tables whose keys are found by a hash.
//!
//! ```text
//! table   data | an object for its fields | how many keys
//! data    where they went | entries that were used | the last entry of each bucket | entries: key, next one, value
//! ```
//!
//! The entries stand in the order in which their keys came. One that is deleted keeps its place, so that whoever goes
//! through the table still knows where he is. When the places are full, the data is made anew without them, with as many
//! buckets as it needs, and the old one says where they went. A set has no values.
//!
//! The weak ones keep their keys like the others: nothing can see the difference but the memory.

use crate::builtin::Call;
use crate::fault::{Fault, Raised};
use crate::machine::Machine;
use crate::memory::{Shape, WORD};
use crate::object::{ARRAY_HEAD, DELETED};
use crate::value::{Kind, Value};
use crate::word::Word;

const TABLE_WORDS: usize = 3;
const DATA: usize = 0;
const COUNT: usize = 2;
/// The new data after this one: [`Value::EMPTY`] when there is none, and `null` when the table was emptied.
const MOVED: usize = 0;
const USED: usize = 1;
const BUCKETS: usize = 2;
/// The places of an entry.
const KEY: usize = 0;
const NEXT: usize = 1;
const VALUE: usize = 2;
/// So many entries for each bucket, before there are more of those.
const LOAD: usize = 2;
/// The bytes of a text that its hash is made of.
const HASHED: usize = 64;

/// What a table is, as its detail says.
const IS_SET: u8 = 1;
const IS_WEAK: u8 = 2;

/// What goes through a table, as a list that the library has: the table, its data, the next entry, and what was found.
const CURSOR_TABLE: usize = ARRAY_HEAD;
const CURSOR_DATA: usize = ARRAY_HEAD + 1;
const CURSOR_AT: usize = ARRAY_HEAD + 2;
const CURSOR_KEY: usize = ARRAY_HEAD + 3;
const CURSOR_VALUE: usize = ARRAY_HEAD + 4;
const CURSOR_WORDS: usize = ARRAY_HEAD + 5;

/// The data of a table, and how it is laid out.
#[derive(Clone, Copy)]
struct Data {
    block: u16,
    buckets: usize,
    /// The words of an entry.
    size: usize,
}

impl Data {
    fn entry(self, index: usize) -> usize {
        BUCKETS + self.buckets + index * self.size
    }

    fn has_values(self) -> bool {
        self.size > VALUE
    }
}

impl Machine<'_> {
    /// An empty table of a kind: that of its word among those that make tables.
    pub fn new_table(&mut self, kind: u8) -> Result<Value, Raised> {
        let table = self.memory.allocate(Shape::Table, TABLE_WORDS * WORD)?;
        self.memory.set_detail(table, kind);
        self.memory.set(table, COUNT, Value::int(0));
        Ok(Value::block(table))
    }

    /// How many keys a table has. The weak ones do not say it.
    pub fn table_size(&self, value: Value) -> Option<Value> {
        let table = self.block_of(value, Shape::Table)?;
        (self.memory.detail(table) & IS_WEAK == 0).then(|| self.memory.get(table, COUNT))
    }

    fn count_in(&self, block: u16, index: usize) -> usize {
        self.memory.get(block, index).as_int().unwrap_or(0) as usize
    }

    fn data_of(&self, table: u16, data: Value) -> Option<Data> {
        let size = if self.memory.detail(table) & IS_SET != 0 { VALUE } else { VALUE + 1 };
        data.as_block().map(|block| Data { block, buckets: 1 << self.memory.detail(block), size })
    }

    /// The bucket of a key among so many.
    fn bucket(&self, key: Value, buckets: usize) -> usize {
        let mix = |hash: u32, word: u32| (hash ^ word).wrapping_mul(0x9e37_79b1).rotate_left(13);
        let hash = match (self.text(key), self.number(key)) {
            (Some(text), _) => {
                self.memory.add_work(4);
                let start = text.iter().take(HASHED).fold(0, |hash, byte| mix(hash, *byte as u32));
                mix(start, text.len() as u32)
            }
            (_, Some(number)) if key.as_int().is_none() => {
                let bits = if number.is_nan() { 0 } else { number.to_bits() };
                mix(bits as u32, (bits >> 32) as u32)
            }
            _ => mix(0, key.to_bits()),
        };
        (hash ^ hash >> 16) as usize & (buckets - 1)
    }

    /// Whether two keys are the same one: texts with the same letters are, and so is NaN and itself.
    fn is_same_key(&self, one: Value, other: Value) -> Result<bool, Raised> {
        if one == other {
            return Ok(true);
        }
        Ok(match (self.text(one), self.text(other), self.number(one), self.number(other)) {
            (Some(one), Some(other), ..) => one.len() == other.len() && self.is_equal(one, other)?,
            (.., Some(one), Some(other)) => one == other || one.is_nan() && other.is_nan(),
            _ => false,
        })
    }

    /// The entry that a word names, counted from 1, or 0.
    fn next_entry(&self, block: u16, at: usize) -> usize {
        self.memory.get(block, at).as_int().map_or(0, |index| index as usize + 1)
    }

    /// The entry of a key.
    fn find_entry(&self, data: Data, key: Value) -> Result<Option<usize>, Raised> {
        let task = &self.memory.task;
        let found = task.once(|| {
            let mut at = match task.at() {
                0 => self.next_entry(data.block, BUCKETS + self.bucket(key, data.buckets)),
                at => at,
            };
            while let Some(index) = at.checked_sub(1) {
                self.memory.add_work(1);
                task.go_to(at)?;
                let entry = data.entry(index);
                if self.is_same_key(self.memory.get(data.block, entry + KEY), key)? {
                    return Ok(Value::int(entry as i32));
                }
                at = self.next_entry(data.block, entry + NEXT);
            }
            Ok(Value::NULL)
        })?;
        Ok(found.as_int().map(|entry| entry as usize))
    }

    /// Puts an entry behind the last one, where there is room for it.
    fn put_entry(&mut self, data: Data, key: Value, value: Value) {
        let index = self.count_in(data.block, USED);
        let (entry, bucket) = (data.entry(index), BUCKETS + self.bucket(key, data.buckets));
        self.memory.set(data.block, entry + KEY, key);
        self.memory.set(data.block, entry + NEXT, self.memory.get(data.block, bucket));
        if data.has_values() {
            self.memory.set(data.block, entry + VALUE, value);
        }
        self.memory.set(data.block, bucket, Value::int(index as i32));
        self.memory.set(data.block, USED, Value::int(index as i32 + 1));
    }

    /// New data with the entries of the old one that were not deleted, and with room for more.
    fn renew(&mut self, old: Option<Data>, count: usize, size: usize) -> Result<Data, Raised> {
        let buckets = (count / LOAD + 1).next_power_of_two().max(4);
        let words = BUCKETS + buckets + (count + count / 4 + 2) * size;
        let block = self.memory.allocate(Shape::Scope, words * WORD)?;
        let new = Data { block, buckets, size };
        if self.memory.task.finished().is_some() {
            return Ok(new);
        }
        if self.memory.task.at() == 0 {
            self.memory.set_detail(block, buckets.ilog2() as u8);
            self.memory.set(block, USED, Value::int(0));
        }
        let used = old.map_or(0, |old| self.count_in(old.block, USED));
        while let Some(old) = old.filter(|_| self.memory.task.at() < used) {
            let index = self.memory.task.at();
            let [key, value] = [KEY, VALUE].map(|place| self.memory.get(old.block, old.entry(index) + place));
            if key != DELETED {
                self.put_entry(new, key, value);
            }
            self.memory.add_work(2);
            self.memory.task.go_to(index + 1)?;
        }
        self.memory.task.finish(Value::EMPTY);
        Ok(new)
    }

    /// Does what is of [`Code::Tables`](crate::device::Code::Tables).
    pub fn call_tables(&mut self, word: Word, call: Call) -> Result<Value, Raised> {
        let [key, value] = [0, 1].map(|index| self.argument_of(call, index));
        match word {
            Word::Step => self.step_on(key),
            _ => self.use_table(word, self.memory.stack(call.this), key, value),
        }
    }

    /// `add`, `set`, `get`, `has`, `delete` or `clear` of a table.
    pub fn use_table(&mut self, word: Word, this: Value, key: Value, value: Value) -> Result<Value, Raised> {
        let table = self.block_of(this, Shape::Table).filter(|table| {
            let kind = self.memory.detail(*table);
            match word {
                Word::Add => kind & IS_SET != 0,
                Word::Set | Word::Get => kind & IS_SET == 0,
                Word::Clear => kind & IS_WEAK == 0,
                _ => true,
            }
        });
        let Some(table) = table else { return Err(self.unknown(Value::known(word), Fault::WrongObject)) };
        let old = self.data_of(table, self.memory.get(table, DATA));
        if word == Word::Clear {
            self.empty(table, old);
            return Ok(Value::UNDEFINED);
        }
        let key = match self.kind(key) {
            Kind::Text => self.as_letters(key)?,
            Kind::Number if self.number(key) == Some(0.0) => Value::int(0),
            _ => key,
        };
        let count = self.count_in(table, COUNT);
        let found = match old {
            Some(old) => self.find_entry(old, key)?.map(|entry| (old, entry)),
            None => None,
        };
        match (word, found) {
            (Word::Get, None) => Ok(Value::UNDEFINED),
            (Word::Get, Some((data, entry))) => Ok(self.memory.get(data.block, entry + VALUE)),
            (Word::Has, _) => Ok(Value::bool(found.is_some())),
            (Word::Delete, None) => Ok(Value::FALSE),
            (Word::Delete, Some((data, entry))) => {
                self.memory.set(data.block, entry + KEY, DELETED);
                if data.has_values() {
                    self.memory.set(data.block, entry + VALUE, Value::UNDEFINED);
                }
                self.memory.set(table, COUNT, Value::int(count as i32 - 1));
                if count == 1 {
                    self.empty(table, old);
                }
                Ok(Value::TRUE)
            }
            (_, Some((data, entry))) => {
                if data.has_values() {
                    self.memory.set(data.block, entry + VALUE, value);
                }
                Ok(this)
            }
            (_, None) => {
                let is_weak = self.memory.detail(table) & IS_WEAK != 0;
                if is_weak && self.is_plain(key) {
                    return Err(self.no_object(key));
                }
                let used = old.map_or(0, |old| self.count_in(old.block, USED));
                let (data, used) = match old.filter(|old| used < LOAD * old.buckets) {
                    Some(data) => (data, used),
                    None => (self.renew(old, count, if word == Word::Set { VALUE + 1 } else { VALUE })?, count),
                };
                self.memory.grow(data.block, data.entry(used + 1), used / 4 * data.size)?;
                if let Some(old) = old.filter(|old| old.block != data.block) {
                    self.memory.set(old.block, MOVED, Value::block(data.block));
                }
                self.put_entry(data, key, value);
                self.memory.set(table, DATA, Value::block(data.block));
                self.memory.set(table, COUNT, Value::int(count as i32 + 1));
                Ok(this)
            }
        }
    }

    fn empty(&mut self, table: u16, data: Option<Data>) {
        if let Some(data) = data {
            self.memory.set(data.block, MOVED, Value::NULL);
        }
        self.memory.set(table, DATA, Value::EMPTY);
        self.memory.set(table, COUNT, Value::int(0));
    }

    /// Goes to the next entry of a table, and says whether there is one. What is added while something goes through it comes
    /// too, and a table that was emptied begins again.
    pub fn step_on(&mut self, cursor: Value) -> Result<Value, Raised> {
        let cursor = self.block_of(cursor, Shape::Array).filter(|cursor| self.memory.words(*cursor) >= CURSOR_WORDS);
        let place = |index| cursor.map_or(Value::EMPTY, |cursor| self.memory.get(cursor, index));
        let table = self.block_of(place(CURSOR_TABLE), Shape::Table);
        let (Some(cursor), Some(table)) = (cursor, table) else {
            return Err(self.unknown(Value::known(Word::MapType), Fault::WrongObject));
        };
        let at = place(CURSOR_AT).as_int().unwrap_or(0) as usize;
        let Some(data) = self.data_of(table, place(CURSOR_DATA)) else {
            let data = self.memory.get(table, DATA);
            if data == Value::EMPTY {
                return Ok(Value::FALSE);
            }
            return self.go_from(cursor, data, 0);
        };
        let moved = self.memory.get(data.block, MOVED);
        if moved == Value::NULL {
            return self.go_from(cursor, Value::EMPTY, 0);
        }
        if moved != Value::EMPTY {
            // The old data does not change any more, and those of its entries that were deleted are not in the new one.
            let task = &self.memory.task;
            let left = task.once(|| {
                let mut left = task.started().as_int().unwrap_or(0);
                for index in task.at()..at {
                    left += (self.memory.get(data.block, data.entry(index)) != DELETED) as i32;
                    self.memory.add_work(1);
                    task.start(Value::int(left));
                    task.go_to(index + 1)?;
                }
                Ok(Value::int(left))
            })?;
            return self.go_from(cursor, moved, left.as_int().unwrap_or(0));
        }
        let used = self.count_in(data.block, USED);
        let mut index = at.max(self.memory.task.at());
        while index < used && self.memory.get(data.block, data.entry(index)) == DELETED {
            index += 1;
            self.memory.add_work(1);
            self.memory.task.go_to(index)?;
        }
        let is_there = index < used;
        if is_there {
            let entry = data.entry(index);
            let value = if data.has_values() { VALUE } else { KEY };
            self.memory.set(cursor, CURSOR_KEY, self.memory.get(data.block, entry + KEY));
            self.memory.set(cursor, CURSOR_VALUE, self.memory.get(data.block, entry + value));
        }
        self.memory.set(cursor, CURSOR_AT, Value::int((index + is_there as usize) as i32));
        Ok(Value::bool(is_there))
    }

    /// The step begins again with the cursor in other data.
    fn go_from(&mut self, cursor: u16, data: Value, at: i32) -> Result<Value, Raised> {
        self.memory.set(cursor, CURSOR_DATA, data);
        self.memory.set(cursor, CURSOR_AT, Value::int(at));
        self.memory.task.start_over().map(|()| Value::FALSE)
    }
}
