// SPDX-License-Identifier: GPL-3.0-only

//! What the first read of a file finds out for the second one: which names there are, where each one is seen, and which of
//! them outlive their function.
//!
//! All of it is in the memory that the reader was given, and none in that of the script:
//!
//! ```text
//! | a scope, its names, a scope, ... | names and uses of the scopes that are open | free | the stack of the parser |
//! ```
//!
//! A name that is used waits in the scope that is open. When that closes, what it did not declare goes to the scope around
//! it. So a scope has no name twice, neither as a use nor as a declaration, and a closed one has only what it declares.
//!
//! Between the scopes are notes: what the second read has to know of a place before it has read on, such as that a `try` has
//! a `finally`.
//!
//! No letters are kept. Two names are the same when two different hashes of 32 bits are.

use crate::fault::Fault;

/// What a name is known by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hash(u32, u32);

impl Hash {
    pub const EMPTY: Self = Self(0, 0x811c_9dc5);
    pub const ARGUMENTS: Self = Self::of(b"arguments");
    const EVAL: Self = Self::of(b"eval");

    /// Whether a script can use the name and not declare it.
    fn is_taken(self) -> bool {
        self == Self::ARGUMENTS || self == Self::EVAL
    }

    pub const fn with(self, byte: u8) -> Self {
        Self(self.0.wrapping_mul(31).wrapping_add(byte as u32), (self.1 ^ byte as u32).wrapping_mul(0x0100_0193))
    }

    const fn of(text: &[u8]) -> Self {
        let (mut hash, mut index) = (Self::EMPTY, 0);
        while index < text.len() {
            hash = hash.with(text[index]);
            index += 1;
        }
        hash
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Kind {
    /// Not declared where it stands.
    Use,
    Let,
    Const,
    Var,
    Function,
    Parameter,
    /// The name of a function inside of itself.
    Itself,
    /// The list of the arguments.
    Arguments,
    /// The error of a `catch`.
    Catch,
}

const KINDS: [Kind; 9] = [
    Kind::Use,
    Kind::Let,
    Kind::Const,
    Kind::Var,
    Kind::Function,
    Kind::Parameter,
    Kind::Itself,
    Kind::Arguments,
    Kind::Catch,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Region {
    File,
    /// A function that is a statement. It is there before the statements around it run.
    Function,
    /// One that is a value.
    Expression,
    Arrow,
    Block,
    /// The block of a function whose parameters have values of their own, which do not see the names in it.
    Body,
    /// A bracket, which turns out to be the parameters of an arrow or nothing.
    Group,

    // From here on, what is no scope but a note.
    /// Nothing worth to know.
    Nothing,
    /// A `try` with a `finally`.
    Finally,
    /// The same, with a `catch`.
    CatchFinally,
}

const REGIONS: [Region; 10] = [
    Region::File,
    Region::Function,
    Region::Expression,
    Region::Arrow,
    Region::Block,
    Region::Body,
    Region::Group,
    Region::Nothing,
    Region::Finally,
    Region::CatchFinally,
];

impl Region {
    pub fn is_function(self) -> bool {
        matches!(self, Self::Function | Self::Expression | Self::Arrow)
    }

    /// Whether a `var` stays in it.
    fn has_vars(self) -> bool {
        self.is_function() || matches!(self, Self::File | Self::Body)
    }
}

/// A scope of the file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scope {
    pub region: Region,
    /// Whether it is a block of memory while it runs.
    pub is_entered: bool,
    /// Where the token is that opens it.
    pub start: u32,
    /// Its names. While it is open in the first read, where they start among the open ones.
    pub names: u16,
    pub count: u16,
    pub parent: u16,
    /// Where the code is that makes its functions.
    pub code: u16,
}

/// A name, or the use of one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Name {
    pub hash: Hash,
    pub kind: Kind,
    flags: u8,
    pub slot: u16,
}

impl Name {
    /// A function inside of its own uses it, so it is in a block of memory.
    pub const CAPTURED: u8 = 1;
    /// It can be used before it has a value.
    pub const EARLY: u8 = 2;
    /// Its value is being worked out.
    pub const PENDING: u8 = 4;
    /// It stands where a parameter would, if this is an arrow.
    pub const CANDIDATE: u8 = 8;
    const TWICE: u8 = 16;
    /// In the second read: it has its value.
    pub const DONE: u8 = 32;
    const IS_NAME: u8 = 128;

    pub fn is(self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    pub fn with(mut self, flag: u8) -> Self {
        self.flags |= flag;
        self
    }

    /// Whether there is a time at which it has no value.
    pub fn can_be_early(self) -> bool {
        matches!(self.kind, Kind::Let | Kind::Const | Kind::Parameter)
    }
}

type Record = [[u8; 4]; 3];

impl Name {
    fn to_record(self) -> Record {
        let [a, b] = self.slot.to_le_bytes();
        let last = [self.kind as u8, self.flags | Self::IS_NAME, a, b];
        [self.hash.0.to_le_bytes(), self.hash.1.to_le_bytes(), last]
    }

    fn from_record([a, b, [kind, flags, c, d]]: Record) -> Self {
        Self {
            hash: Hash(u32::from_le_bytes(a), u32::from_le_bytes(b)),
            kind: KINDS.get(kind as usize).copied().unwrap_or(Kind::Use),
            flags,
            slot: u16::from_le_bytes([c, d]),
        }
    }
}

impl Scope {
    const ENTERED: u8 = 16;

    fn to_record(self) -> Record {
        let [a, b, c, _] = self.start.to_le_bytes();
        let kind = self.region as u8 | if self.is_entered { Self::ENTERED } else { 0 };
        let ([d, e], [f, g]) = (self.names.to_le_bytes(), self.count.to_le_bytes());
        let ([h, i], [j, k]) = (self.parent.to_le_bytes(), self.code.to_le_bytes());
        // There are fewer than 2^15 records, so the byte that has the flags of a name never has `IS_NAME` here.
        [[a, b, c, kind], [d, e, f, g], [h, i, j, k]]
    }

    fn from_record([[a, b, c, kind], [d, e, f, g], [h, i, j, k]]: Record) -> Self {
        Self {
            region: REGIONS.get((kind & 15) as usize).copied().unwrap_or(Region::Nothing),
            is_entered: kind & Self::ENTERED != 0,
            start: u32::from_le_bytes([a, b, c, 0]),
            names: u16::from_le_bytes([d, e]),
            count: u16::from_le_bytes([f, g]),
            parent: u16::from_le_bytes([h, i]),
            code: u16::from_le_bytes([j, k]),
        }
    }
}

const RECORD: usize = 3;
/// No scope.
pub(crate) const NONE: u16 = 0x7fff;

/// What the scope that closes still has to look at.
#[derive(Clone, Copy)]
struct Closing {
    /// Where its names start among the open ones, and the next one.
    first: usize,
    next: usize,
}

pub(crate) struct Tables<'r> {
    words: &'r mut [[u8; 4]],
    /// How many records are done.
    records: usize,
    /// How many names and uses are open.
    open: usize,
    /// The words on the stack of the parser.
    pub depth: usize,
    /// The scope that is open.
    pub scope: u16,
    /// In the second read: the scope that opens next, if the file did not change.
    next: usize,
    closing: Option<Closing>,
    /// The records that were looked at, for whoever measures the time.
    pub work: usize,
}

impl<'r> Tables<'r> {
    pub fn new(words: &'r mut [[u8; 4]]) -> Self {
        Self { words, records: 0, open: 0, depth: 0, scope: NONE, next: 0, closing: None, work: 0 }
    }

    // The stack of the parser.

    pub fn push(&mut self, word: u32) -> Result<(), Fault> {
        self.need(0)?;
        self.depth += 1;
        let at = self.words.len() - self.depth;
        self.words[at] = word.to_le_bytes();
        Ok(())
    }

    pub fn pop(&mut self) -> u32 {
        let word = self.below(0);
        self.depth = self.depth.saturating_sub(1);
        word
    }

    pub fn below(&self, count: usize) -> u32 {
        let at = (self.words.len() + count).wrapping_sub(self.depth);
        self.words.get(at).map_or(0, |word| u32::from_le_bytes(*word))
    }

    /// The word that was put there when the stack was so deep.
    pub fn at(&self, depth: usize) -> u32 {
        self.below(self.depth.wrapping_sub(depth))
    }

    pub fn set_at(&mut self, depth: usize, word: u32) {
        let at = self.words.len().wrapping_sub(depth);
        if let Some(place) = self.words.get_mut(at) {
            *place = word.to_le_bytes();
        }
    }

    /// Whether so many records and a word fit.
    fn need(&self, records: usize) -> Result<(), Fault> {
        let records = self.records + self.open + records;
        if records > NONE as usize || records * RECORD + self.depth >= self.words.len() {
            return Err(Fault::TooLarge);
        }
        Ok(())
    }

    // Records.

    fn record(&self, index: usize) -> Record {
        let at = index * RECORD;
        self.words.get(at..at + RECORD).and_then(|record| record.try_into().ok()).unwrap_or_default()
    }

    fn set_record(&mut self, index: usize, record: Record) {
        let at = index * RECORD;
        if let Some(place) = self.words.get_mut(at..at + RECORD) {
            place.copy_from_slice(&record);
        }
    }

    pub fn name(&self, index: usize) -> Name {
        Name::from_record(self.record(index))
    }

    pub fn set_name(&mut self, index: usize, name: Name) {
        self.set_record(index, name.to_record());
    }

    pub fn get(&self, scope: u16) -> Scope {
        Scope::from_record(self.record(scope as usize))
    }

    pub fn set(&mut self, scope: u16, to: Scope) {
        self.set_record(scope as usize, to.to_record());
    }

    /// Takes an open record away and puts one behind the ones that are done, or only the latter.
    fn finish_record(&mut self, taken: Option<usize>, record: Record) {
        let end = self.records + taken.unwrap_or(self.open);
        self.words.copy_within(self.records * RECORD..end * RECORD, (self.records + 1) * RECORD);
        self.work += (end - self.records) / 4;
        self.set_record(self.records, record);
        self.records += 1;
        self.open -= taken.is_some() as usize;
    }

    // The first read.

    pub fn open_scope(&mut self, region: Region, start: u32) -> Result<(), Fault> {
        self.need(1)?;
        let (names, parent) = (self.open as u16, self.scope);
        let scope = Scope { region, is_entered: false, start, names, count: 0, parent, code: 0 };
        self.scope = self.records as u16;
        self.finish_record(None, scope.to_record());
        Ok(())
    }

    /// Puts a note on a token. [`Self::end_note`] says what it means, when that is known.
    pub fn add_note(&mut self, start: u32) -> Result<u16, Fault> {
        self.need(1)?;
        let region = Region::Nothing;
        let note = Scope { region, is_entered: false, start, names: 0, count: 0, parent: NONE, code: 0 };
        self.finish_record(None, note.to_record());
        Ok(self.records as u16 - 1)
    }

    pub fn end_note(&mut self, note: u16, region: Region) {
        if region == Region::Nothing && note as usize + 1 == self.records {
            self.drop_last();
        } else {
            let scope = self.get(note);
            self.set(note, Scope { region, ..scope });
        }
    }

    /// Takes the last record that is done away.
    fn drop_last(&mut self) {
        let (from, end) = (self.records, self.records + self.open);
        self.words.copy_within(from * RECORD..end * RECORD, (from - 1) * RECORD);
        self.work += self.open / 4;
        self.records -= 1;
    }

    /// Where the open record of a name is, among those from a place on.
    fn find_open(&mut self, hash: Hash, from: usize, to: usize) -> Option<usize> {
        self.work += to - from;
        (self.records + from..self.records + to).find(|&index| self.name(index).hash == hash)
    }

    /// A name is used in the scope that is open. It says where its record is, as [`Self::declare`] does.
    pub fn add_use(&mut self, hash: Hash, flags: u8) -> Result<u16, Fault> {
        self.add(Name { hash, kind: Kind::Use, flags, slot: 0 })
    }

    /// Declares a name in the scope that is open, and says where its record is among the open ones.
    pub fn declare(&mut self, hash: Hash, kind: Kind, flags: u8) -> Result<u16, Fault> {
        if hash.is_taken() {
            return Err(Fault::Syntax);
        }
        self.add(Name { hash, kind, flags, slot: 0 })
    }

    /// The parameter that a name in the block of a function would hide.
    fn hides_parameter(&mut self, scope: Scope, hash: Hash) -> bool {
        let first = self.get(scope.parent).names;
        scope.region == Region::Body
            && self
                .find_open(hash, first as usize, scope.names as usize)
                .is_some_and(|index| self.name(index).kind == Kind::Parameter)
    }

    /// A declared name has its value from here on.
    pub fn end_pending(&mut self, open: u16) {
        let index = self.records + open as usize;
        let mut name = self.name(index);
        name.flags &= !Name::PENDING;
        self.set_name(index, name);
    }

    /// Adds a name or a use to those of the scope that is open.
    fn add(&mut self, mut new: Name) -> Result<u16, Fault> {
        let scope = self.get(self.scope);
        if new.kind != Kind::Use && self.hides_parameter(scope, new.hash) {
            match new.kind {
                Kind::Var => new.kind = Kind::Use,
                Kind::Function => {}
                _ => return Err(Fault::Twice),
            }
        }
        let index = match self.find_open(new.hash, scope.names as usize, self.open) {
            Some(index) => {
                self.merge(scope.region, index, new)?;
                index
            }
            None => {
                self.need(1)?;
                self.open += 1;
                let index = self.records + self.open - 1;
                self.set_name(index, new);
                index
            }
        };
        Ok((index - self.records) as u16)
    }

    fn merge(&mut self, region: Region, index: usize, new: Name) -> Result<(), Fault> {
        let mut old = self.name(index);
        old.flags |= new.flags & (Name::CAPTURED | Name::CANDIDATE)
            | if old.is(Name::PENDING) { Name::EARLY } else { 0 }
            | if old.is(Name::CANDIDATE) && new.is(Name::CANDIDATE) { Name::TWICE } else { 0 };
        old.kind = match (old.kind, new.kind) {
            (Kind::Use, kind) => {
                if kind != Kind::Use || new.is(Name::CANDIDATE) {
                    old.flags |= Name::EARLY;
                }
                old.flags |= new.flags & Name::PENDING;
                kind
            }
            (kind, Kind::Use) => {
                if kind != Kind::Parameter {
                    old.flags |= new.flags & Name::EARLY;
                }
                kind
            }
            (Kind::Catch, Kind::Var) => {
                // The function around it has that name too.
                old.flags |= Name::TWICE;
                Kind::Catch
            }
            (Kind::Itself, kind) | (Kind::Var, kind @ (Kind::Var | Kind::Function)) => kind,
            (kind @ (Kind::Function | Kind::Parameter), Kind::Var) => kind,
            (Kind::Function | Kind::Parameter, Kind::Function) if region.has_vars() => Kind::Function,
            _ => return Err(Fault::Twice),
        };
        self.set_name(index, old);
        Ok(())
    }

    /// The bracket that is open was the parameters of an arrow.
    pub fn become_arrow(&mut self) -> Result<(), Fault> {
        let mut scope = self.get(self.scope);
        scope.region = Region::Arrow;
        self.set(self.scope, scope);
        for index in self.records + scope.names as usize..self.records + self.open {
            let mut name = self.name(index);
            self.work += 1;
            if name.is(Name::TWICE) {
                return Err(Fault::Twice);
            }
            if name.is(Name::CANDIDATE) {
                if name.hash.is_taken() {
                    return Err(Fault::Syntax);
                }
                name.kind = Kind::Parameter;
                name.flags &= !Name::CANDIDATE;
                self.set_name(index, name);
            }
        }
        Ok(())
    }

    /// Starts to close the scope that is open. [`Self::close_some`] goes on with it.
    pub fn close_scope(&mut self) {
        let mut scope = self.get(self.scope);
        let first = scope.names as usize;
        self.closing = Some(Closing { first, next: first });
        scope.names = self.records as u16;
        self.set(self.scope, scope);
    }

    pub fn is_closing(&self) -> bool {
        self.closing.is_some()
    }

    /// Looks at one name of the scope that closes.
    pub fn close_some(&mut self) -> Result<(), Fault> {
        let Some(Closing { first, next }) = &mut self.closing else { return Ok(()) };
        let (first, at) = (*first, *next);
        let mut scope = self.get(self.scope);
        let parent = self.get(scope.parent);
        self.work += 1;
        if at < self.open {
            let index = self.records + at;
            let mut name = self.name(index);
            if name.kind == Kind::Catch && name.is(Name::TWICE) {
                self.need(1)?;
                name.flags &= !Name::TWICE;
                self.finish_record(None, name.to_record());
                self.set_name(index + 1, Name { kind: Kind::Var, flags: Name::IS_NAME, ..name });
                return Ok(());
            }
            if name.hash == Hash::ARGUMENTS && matches!(scope.region, Region::Function | Region::Expression) {
                name.kind = Kind::Arguments;
            }
            name.flags &= !(Name::CANDIDATE | Name::TWICE);
            let goes_up = name.kind == Kind::Use || name.kind == Kind::Var && !scope.region.has_vars();
            if !goes_up {
                self.finish_record(Some(at), name.to_record());
                return Ok(());
            }
            if name.kind == Kind::Use {
                name.flags &= Name::CAPTURED;
            }
            if scope.region.is_function() {
                name.flags |= Name::CAPTURED;
            }
            if scope.region == Region::Function {
                name.flags |= Name::EARLY;
            }
            let found = if scope.region == Region::File {
                None
            } else {
                self.find_open(name.hash, parent.names as usize, first)
            };
            if let Some(found) = found {
                self.merge(parent.region, found, name)?;
            }
            if found.is_some() || scope.region == Region::File {
                self.open -= 1;
                let last = self.record(self.records + self.open);
                self.set_record(index, last);
            } else {
                if name.kind == Kind::Use {
                    name.flags &= !Name::EARLY;
                }
                self.set_name(index, name);
                self.closing = Some(Closing { first, next: at + 1 });
            }
            return Ok(());
        }
        self.closing = None;
        scope.count = self.records as u16 - scope.names;
        self.set(self.scope, scope);
        if self.records == self.scope as usize + 1
            && matches!(scope.region, Region::Block | Region::Body | Region::Group)
        {
            // Nothing is in it that the second read has to know.
            self.drop_last();
        }
        self.scope = scope.parent;
        Ok(())
    }

    // The second read.

    /// Goes back to the start of the file.
    pub fn rewind(&mut self) {
        (self.scope, self.next, self.depth) = (NONE, 0, 0);
    }

    /// Whether the token at a place opens a scope or has a note, and which kind.
    pub fn next_scope(&mut self, start: u32) -> Option<Region> {
        while self.next < self.records
            && (self.record(self.next)[2][1] & Name::IS_NAME != 0
                || self.get(self.next as u16).region == Region::Nothing)
        {
            self.next += 1;
            self.work += 1;
        }
        let scope = self.get(self.next as u16);
        (self.next < self.records && scope.start == start).then_some(scope.region)
    }

    /// Whether a token has this note, which is not needed any more then.
    pub fn take_note(&mut self, start: u32, region: Region) -> bool {
        let is_there = self.next_scope(start) == Some(region);
        self.next += is_there as usize;
        is_there
    }

    /// Opens the scope that [`Self::next_scope`] found.
    pub fn enter(&mut self) -> Scope {
        self.scope = self.next as u16;
        self.next += 1;
        self.get(self.scope)
    }

    pub fn leave(&mut self) -> Scope {
        let scope = self.get(self.scope);
        self.scope = scope.parent;
        scope
    }

    /// Where the name is that a use means, how many scopes that are blocks of memory lie between, and whether a function
    /// does.
    pub fn find(&mut self, hash: Hash) -> Option<(usize, u16, bool)> {
        let (mut index, mut up, mut is_inside) = (self.scope, 0, false);
        while index != NONE {
            let scope = self.get(index);
            let names = scope.names as usize..scope.names as usize + scope.count as usize;
            self.work += names.len() + 1;
            if let Some(name) = names.into_iter().find(|&name| self.name(name).hash == hash) {
                return Some((name, up, is_inside));
            }
            up += scope.is_entered as u16;
            is_inside |= scope.region.is_function();
            index = scope.parent;
        }
        None
    }
}
