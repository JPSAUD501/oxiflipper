// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;

use embassy_futures::yield_now;
use oxiflipper_rescue::{Crc, NotWritten, PAGE, Piece, Torn};

use crate::{
    Bytes, Changed, Key, LONGEST_NAME, Pages, Writer,
    pages::{PIECE, is_blank, piece, set, wipe},
    record::{Record, Source, Walk, size},
};

/// Why a value is not kept. The one of before still counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unkept {
    /// It has more bytes than its [`Key`] allows.
    TooLong,
    /// The others need the room. It is so until one of them is shorter or gone.
    NoRoom,
    /// The flash did not take it.
    NotWritten,
    /// There is a newer one by now, and nothing counts of what was written of this one.
    Changed,
}

impl From<NotWritten> for Unkept {
    fn from(_: NotWritten) -> Self {
        Self::NotWritten
    }
}

/// What was to be copied cannot be read.
impl From<Torn> for Unkept {
    fn from(_: Torn) -> Self {
        Self::NotWritten
    }
}

impl From<Changed> for Unkept {
    fn from(_: Changed) -> Self {
        Self::Changed
    }
}

/// The store, as far as it has to be remembered: which half counts, and where the next change goes. All the rest is in
/// the flash, so every call is given the same [`Pages`].
#[derive(Debug)]
pub struct Store {
    /// `None` when nothing was ever kept here.
    now: Option<Half>,
}

/// A value as it is there. A change can move it, so it does not outlive one.
#[derive(Clone, Copy, Debug)]
pub struct Value<'s> {
    from: usize,
    length: usize,
    version: u8,
    store: PhantomData<&'s Store>,
}

/// The half that counts. It starts with its number, twice, and the changes come after that.
#[derive(Clone, Copy, Debug)]
struct Half {
    start: usize,
    number: u32,
    /// Where the next change goes.
    end: usize,
    /// Its number is there, and nothing is missing that could still be written of it.
    is_sealed: bool,
}

const MARK: &[u8; 4] = b"OXK1";
/// The two numbers.
const HEAD: usize = 2 * PIECE;

const fn half<P: Pages>() -> usize {
    const { assert!(P::COUNT >= 2 && P::COUNT.is_multiple_of(2), "the store has two halves") };
    P::COUNT / 2 * PAGE
}

impl Store {
    /// What all values together can take, each with its [`Key::room`].
    pub const fn room<P: Pages>() -> usize {
        half::<P>() - HEAD
    }

    /// Looks at what is there. What another firmware left in the pages is no store, and is only taken for room.
    pub fn open<P: Pages>(pages: &P) -> Self {
        let halves = [0, half::<P>()].map(|start| Half::number_at(pages, start).map(|number| (number, start)));
        Self { now: halves.into_iter().flatten().max().map(|(number, start)| Half::open(pages, start, number)) }
    }

    pub fn find(&self, pages: &impl Pages, key: &Key<'_>) -> Option<Value<'_>> {
        let mut walk = self.now?.walk();
        let mut newest = None;
        while let Some(record) = walk.next(pages) {
            if record.name() == key.name().as_bytes() {
                newest = Some(record);
            }
        }
        let record = newest?;
        Some(Value { from: record.value(), length: record.length?, version: record.version, store: PhantomData })
    }

    /// Keeps a value in the place of the one before. One that is there already is not written again.
    pub async fn keep<W: Writer>(
        &mut self,
        pages: &mut W,
        key: &Key<'_>,
        version: u8,
        value: impl Bytes,
    ) -> Result<(), Unkept> {
        if value.length() > key.limit() {
            return Err(Unkept::TooLong);
        }
        if self
            .find(pages.pages(), key)
            .is_some_and(|there| there.version == version && there.is(pages.pages(), &value))
        {
            return Ok(());
        }
        self.change(pages, Source::New { name: key.name().as_bytes(), version, value: Some(&value) }).await
    }

    /// The value does not count anymore. Its bytes stay in the flash until the erases that come later, or until
    /// [`Store::clear`].
    pub async fn forget<W: Writer>(&mut self, pages: &mut W, key: &Key<'_>) -> Result<(), Unkept> {
        if self.find(pages.pages(), key).is_none() {
            return Ok(());
        }
        self.change(pages, Source::New { name: key.name().as_bytes(), version: 0, value: None }).await
    }

    /// Erases all of it, also what nobody here knows. When that is cut, all of it is still there or none is.
    pub async fn clear<W: Writer>(&mut self, pages: &mut W) -> Result<(), NotWritten> {
        let first = self.now.map_or(0, |now| now.start / PAGE);
        // The half that does not count goes before the other, or what it has would count again after a cut. The number
        // is in the first page of a half.
        for page in first + W::Pages::COUNT / 2..first + W::Pages::COUNT {
            wipe(pages, page % W::Pages::COUNT).await?;
        }
        self.now = None;
        for page in first..first + W::Pages::COUNT / 2 {
            if wipe(pages, page).await.is_err() {
                *self = Self::open(pages.pages());
                return Err(NotWritten);
            }
        }
        Ok(())
    }

    /// Whether to keep this, as long as it can be, has to erase pages first. The chip stands still for some 22 ms for
    /// each, so whoever counts time calls [`Store::make_room`] before that.
    pub fn needs_erase<P: Pages>(&self, key: &Key<'_>) -> bool {
        self.now.is_none_or(|now| now.end + key.room() > now.start + half::<P>())
    }

    /// Erases now what [`Store::needs_erase`] asks for, if that is of use.
    pub async fn make_room<W: Writer>(&mut self, pages: &mut W, key: &Key<'_>) -> Result<(), Unkept> {
        self.settle(pages).await;
        if !self.needs_erase::<W::Pages>(key)
            || self.live(pages.pages(), None).await + key.room() > Self::room::<W::Pages>()
        {
            return Ok(());
        }
        self.renew(pages, None).await
    }

    /// How many bytes nobody uses once `changes` are written too: names, each with the length of its new value, or with
    /// none when it is to be gone. Many more values than any firmware keeps are counted with all that they ever were.
    pub fn free<'n, P: Pages>(&self, pages: &P, changes: impl Iterator<Item = (&'n str, Option<usize>)>) -> usize {
        const MOST: usize = 24;
        let mut sizes = [([0; LONGEST_NAME], 0); MOST];
        let mut others = 0;
        let mut count = |name: &[u8], size: usize| {
            let mut whole = [0; LONGEST_NAME];
            whole[..name.len()].copy_from_slice(name);
            match sizes.iter_mut().find(|(there, _)| *there == whole || there[0] == 0) {
                Some(place) => *place = (whole, size),
                None => others += size,
            }
        };
        if let Some(now) = self.now {
            let mut walk = now.walk();
            while let Some(record) = walk.next(pages) {
                count(record.name(), record.length.map_or(0, |_| record.size));
            }
        }
        for (name, length) in changes {
            count(name.as_bytes(), length.map_or(0, |length| size(name.len(), length)));
        }
        let taken = sizes.iter().map(|(_, size)| size).sum::<usize>() + others;
        Self::room::<P>().saturating_sub(taken)
    }

    /// A call that was dropped halfway can leave another half than the one that counts, and the flash knows which it is.
    async fn settle(&mut self, pages: &mut impl Writer) {
        let is_settled = match &mut self.now {
            Some(now) => now.seal(pages).await.is_ok(),
            None => false,
        };
        if !is_settled {
            *self = Self::open(pages.pages());
        }
    }

    async fn change<W: Writer>(&mut self, pages: &mut W, change: Source<'_>) -> Result<(), Unkept> {
        self.settle(pages).await;
        if let Some(now) = &mut self.now {
            match now.append(pages, &change).await {
                Err(Unkept::NotWritten) => {}
                done => return done,
            }
        }
        if self.live(pages.pages(), Some(&change)).await > Self::room::<W::Pages>() {
            return Err(Unkept::NoRoom);
        }
        self.renew(pages, Some(&change)).await
    }

    /// What everything that counts takes, with this change.
    async fn live(&self, pages: &impl Pages, change: Option<&Source<'_>>) -> usize {
        let mut room = change.filter(|change| change.is_value()).map_or(0, Source::size);
        if let Some(now) = self.now {
            let mut walk = now.walk();
            while let Some(record) = next_live(&mut walk, pages, change).await {
                room += record.size;
            }
        }
        room
    }

    /// Writes everything that counts to the other half, with this change, and then that half counts.
    async fn renew<W: Writer>(&mut self, pages: &mut W, change: Option<&Source<'_>>) -> Result<(), Unkept> {
        let before = self.now;
        let (start, number) = before.map_or((0, 1), |now| (half::<W::Pages>() - now.start, now.number + 1));
        for page in 0..W::Pages::COUNT / 2 {
            wipe(pages, start / PAGE + page).await?;
        }
        let mut next = Half { start, number, end: start + HEAD, is_sealed: false };
        if let Some(now) = before {
            let mut walk = now.walk();
            while let Some(record) = next_live(&mut walk, pages.pages(), change).await {
                next.append(pages, &Source::Copy(&record)).await?;
            }
        }
        if let Some(change) = change.filter(|change| change.is_value()) {
            next.append(pages, change).await?;
        }
        // From the first number on it counts, also when this is dropped then.
        if self.now.insert(next).seal(pages).await.is_err() {
            self.now = before;
            // It must not count later, when the half of before has got more changes.
            _ = pages.erase(start / PAGE).await;
            return Err(Unkept::NotWritten);
        }
        Ok(())
    }
}

/// The next one that has a value, that no later one replaces, and that this change does not replace either.
async fn next_live(walk: &mut Walk, pages: &impl Pages, change: Option<&Source<'_>>) -> Option<Record> {
    while let Some(record) = walk.next(pages) {
        // To look for a later one takes a while, and others have their turn in between.
        yield_now().await;
        let is_same = |name: &[u8]| name == record.name();
        if record.length.is_none() || change.is_some_and(|change| is_same(change.name())) {
            continue;
        }
        let mut later = *walk;
        let mut is_replaced = false;
        while !is_replaced && let Some(other) = later.next(pages) {
            is_replaced = is_same(other.name());
        }
        if !is_replaced {
            return Some(record);
        }
    }
    None
}

impl Half {
    fn open<P: Pages>(pages: &P, start: usize, number: u32) -> Self {
        let all = start + half::<P>();
        let mut walk = Walk { at: start + HEAD, end: all };
        let mut end = walk.at;
        while walk.next(pages).is_some() {
            end = walk.at;
        }
        // What was cut is there too, and nothing can be written over it.
        let last = (end..all).step_by(PIECE).rev().find(|at| !is_blank(pages, *at));
        let end = last.map_or(end, |at| at + PIECE);
        Self { start, number, end, is_sealed: false }
    }

    fn number_at(pages: &impl Pages, start: usize) -> Option<u32> {
        [start, start + PIECE].into_iter().find_map(|at| {
            let there = piece(pages, at).ok()?;
            let [a, b, c, d, ..] = there;
            let number = u32::from_le_bytes([a, b, c, d]);
            (there == head(number)).then_some(number)
        })
    }

    const fn walk(&self) -> Walk {
        Walk { at: self.start + HEAD, end: self.end }
    }

    /// When the power went while the number was written, that one can read as right and be lost later. So the other one
    /// is written before anything else that relies on it. One of them is enough.
    async fn seal(&mut self, pages: &mut impl Writer) -> Result<(), NotWritten> {
        if self.is_sealed {
            return Ok(());
        }
        for at in [self.start, self.start + PIECE] {
            if is_blank(pages.pages(), at) {
                _ = set(pages, at, &head(self.number)).await;
            }
        }
        self.is_sealed = Self::number_at(pages.pages(), self.start) == Some(self.number);
        if self.is_sealed { Ok(()) } else { Err(NotWritten) }
    }

    /// A place that does not take it, because it was cut there or is worn out, is left behind.
    async fn append<W: Writer>(&mut self, pages: &mut W, change: &Source<'_>) -> Result<(), Unkept> {
        const TRIES: usize = 3;
        for _ in 0..TRIES {
            let at = self.end;
            if at + change.size() > self.start + half::<W::Pages>() {
                break;
            }
            self.end += change.size();
            match change.write(pages, at).await {
                Err(Unkept::NotWritten) => {}
                done => return done,
            }
        }
        Err(Unkept::NotWritten)
    }
}

/// How a half says that it counts, and which of the two is the newer one.
fn head(number: u32) -> Piece {
    let number = number.to_le_bytes();
    let mut sum = Crc::new();
    sum.add(MARK);
    sum.add(&number);
    let mut head = [0; PIECE];
    head[..4].copy_from_slice(&number);
    head[4..].copy_from_slice(&sum.sum().to_le_bytes());
    head
}

impl Value<'_> {
    /// How the bytes are meant, as whoever kept it said.
    pub const fn version(&self) -> u8 {
        self.version
    }

    pub const fn len(&self) -> usize {
        self.length
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Reads from this byte of the value on, and says how many there were for `into`. It is 0 at the end.
    pub fn read(&self, pages: &impl Pages, from: usize, into: &mut [u8]) -> Result<usize, Torn> {
        let count = self.length.saturating_sub(from).min(into.len());
        pages.read(self.from + from, &mut into[..count])?;
        Ok(count)
    }

    fn is(&self, pages: &impl Pages, value: &impl Bytes) -> bool {
        const PART: usize = 64;
        let (mut there, mut new) = ([0; PART], [0; PART]);
        self.length == value.length()
            && (0..self.length).step_by(PART).all(|from| {
                let count = PART.min(self.length - from);
                let (there, new) = (&mut there[..count], &mut new[..count]);
                self.read(pages, from, there).is_ok() && value.read(from, new).is_ok() && there == new
            })
    }
}
