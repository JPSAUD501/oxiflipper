// SPDX-License-Identifier: GPL-3.0-only

use core::mem;

use oxiflipper_rescue::{Crc, NotWritten, PAGE, Piece};

use crate::{
    Key, Pages, Writer,
    key::{SMALL, room},
    pages::{BLANK, PIECE, is_erased, piece, set, wipe},
    part::{Head, MOST, Part, first, size},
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

/// Why a value that has to be there says nothing: see [`Store::insist`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unusable {
    /// It is damaged, or gone.
    Lost,
    /// It is whole, and a later firmware wrote it in its own way.
    Foreign,
}

/// Gives the bytes of a value from this one on, as many as there is place for. It says no when there is another value in its
/// place by now: others have their turn while it is written.
pub type Source<'s> = &'s dyn Fn(usize, &mut [u8]) -> bool;

/// A value that a store begins with.
#[derive(Clone, Copy, Debug)]
pub struct First<'a> {
    pub key: Key,
    pub version: u8,
    pub value: &'a [u8],
}

/// A value as it is there. A change can move it, so it does not outlive one.
#[derive(Clone, Copy)]
pub struct Value {
    last: Head,
    pub version: u8,
}

impl Value {
    pub const fn length(self) -> usize {
        self.last.end() - 1
    }
}

/// The store, as far as it has to be remembered. All the rest is in the flash, so every call is given the same [`Pages`].
///
/// Places are counted on from the first page that there ever was: page after page, each of them in the place of the one that
/// was so many before it as there are pages.
///
/// There is a store only when it has its first value, which [`Store::begin`] asks for. So no other value can come before that
/// one, and when it is not there it was lost.
#[derive(Clone, Debug)]
pub struct Store {
    /// The number of the page where the next part goes.
    page: u32,
    /// How many before it count too.
    back: u32,
    /// Where in that page.
    end: usize,
    /// Of what was written before the last start, the last part can read as right and be lost later, when the power went right
    /// there. So nothing relies on it until it is there once more. `None` when that is so.
    doubt: Option<(u32, usize)>,
}

/// Where the next part is looked for, in pages and in bytes.
type Place = (u32, usize);

const MARK: u32 = u32::from_le_bytes(*b"OXK2");
/// A page starts with its number, twice, and how many before it count.
const HEAD: usize = 2 * PIECE;
/// What a page has room for at least, because a part is only made shorter when enough of it goes here.
const FULL: usize = PAGE - HEAD - PIECE - SMALL;
/// How often a part is tried in another place, because one was cut there or is worn out.
const TRIES: usize = 3;

/// What a page starts with.
fn name(page: u32, back: u32) -> Piece {
    let mut sum = Crc::new();
    let word = (page << 8 | back).to_le_bytes();
    sum.add(&MARK.to_le_bytes());
    sum.add(&word);
    let ([a, b, c, d], [e, f, g, h]) = (word, sum.sum().to_le_bytes());
    [a, b, c, d, e, f, g, h]
}

const fn start<P: Pages>(page: u32) -> usize {
    page as usize % P::COUNT * PAGE
}

type Newest = [usize; MOST + 1];

impl Store {
    /// How many pages count at most. The one that is left is where the next one goes.
    const fn most<P: Pages>() -> usize {
        const { assert!(P::COUNT >= 3, "one page is always free, and one is what goes there") };
        P::COUNT - 1
    }

    /// What all values together can take, each with its [`Key::room`], beside one more that is written in the place of the
    /// one before.
    pub const fn room<P: Pages>() -> usize {
        Self::most::<P>() * FULL
    }

    /// Looks at what is there, and finds none when nothing was ever kept here, also when the power went as a store began.
    /// What another firmware left in the pages is no store either, and is only taken for room.
    pub fn open<P: Pages>(pages: &P) -> Option<Self> {
        let (mut newest, mut without_number) = ((0, 0), None);
        for at in 0..P::COUNT {
            for place in [at * PAGE, at * PAGE + PIECE] {
                let Some(there) = piece(pages, place) else { continue };
                let [back, a, b, c, ..] = there;
                let (page, back) = (u32::from_le_bytes([a, b, c, 0]), u32::from(back));
                if there == name(page, back) && page as usize % P::COUNT == at {
                    newest = newest.max((page, back));
                }
            }
            // Both its numbers were damaged since. A page that was cut before it counted has nothing yet in the second place.
            let one = Self { page: (P::COUNT + at) as u32, back: 0, end: PAGE, doubt: None };
            if piece(pages, at * PAGE + PIECE) != Some(BLANK) && one.next(pages, &mut one.first()).is_some_and(|part| part.is_whole) {
                without_number = without_number.or(Some((one.page, 0)));
            }
        }
        let (page, back) = Some(newest).filter(|(page, _)| *page > 0).or(without_number)?;
        let (from, mut store) = (start::<P>(page), Self { page, back, end: PAGE, doubt: None });
        // What was cut is there too, and nothing can be written over it. A value can end in pieces that are as after an erase.
        let used = |at: &usize| piece(pages, from + at) != Some(BLANK);
        let mut end = (HEAD..PAGE).step_by(PIECE).rev().find(used).map_or(HEAD, |at| at + PIECE);
        let mut place = (page, HEAD);
        while let Some(part) = store.next(pages, &mut place) {
            end = if part.is_whole { end.max(place.1) } else { end };
        }
        store.end = end;
        store.doubt = Some((page, end));
        Some(store)
    }

    /// Makes one that has this value. It is for pages where [`Store::open`] finds no store.
    pub fn begin(pages: &mut impl Writer, first: First<'_>) -> Result<Self, Unkept> {
        let mut store = Self { page: 0, back: 0, end: PAGE, doubt: None };
        store.turn(pages, Some(&[first]))?;
        Ok(store)
    }

    /// Throws everything away, also what nobody here knows, and has these values instead. When that is cut, either all
    /// that there was still counts, or these do.
    ///
    /// What there was is erased after that. When that could not be done, or the power went meanwhile, [`Store::tidy`] does
    /// it.
    pub fn begin_again(&mut self, pages: &mut impl Writer, first: &[First<'_>]) -> Result<(), Unkept> {
        self.turn(pages, Some(first))?;
        _ = self.tidy(pages);
        Ok(())
    }

    /// Erases what is left of before the store began. It is for each start of the device.
    pub fn tidy<W: Writer>(&self, pages: &mut W) -> Result<(), NotWritten> {
        // Only a store that is younger than its pages has some that never counted.
        for more in 1..(W::Pages::COUNT as u32).saturating_sub(self.back) {
            let page = start::<W::Pages>(self.page + more) / PAGE;
            if self.back as usize + 1 < Self::most::<W::Pages>() && !is_erased(pages.pages(), page) {
                wipe(pages, page)?;
            }
        }
        Ok(())
    }

    const fn first(&self) -> Place {
        (self.page - self.back, HEAD)
    }

    /// Goes from one part to the next, from the oldest on. What is damaged is passed over piece by piece, so it takes nothing
    /// with it. Of that it only gives what may have been the start of a part.
    fn next<P: Pages>(&self, pages: &P, place: &mut Place) -> Option<Part> {
        loop {
            let (page, at) = *place;
            let end = if page == self.page { self.end } else { PAGE };
            if at >= end {
                if page >= self.page {
                    return None;
                }
                *place = (page + 1, HEAD);
                continue;
            }
            let from = start::<P>(page);
            place.1 += PIECE;
            if let Some(part) = Part::read(pages, from + at, from + end) {
                if part.is_whole {
                    place.1 = at + size(part.head.count());
                }
                return Some(part);
            }
        }
    }

    /// Where the part is that ends each value, which is what makes it count. 0 is for a number without one.
    fn newest(&self, pages: &impl Pages, without: Option<Place>) -> Newest {
        let (mut newest, mut turns, mut place) = ([0; MOST + 1], [0; MOST + 1], self.first());
        while let Some(part) = self.next(pages, &mut place) {
            let (number, turn) = (usize::from(part.head.number()), part.head.turn());
            // The value right before another one can be behind it: see `Store::turn`.
            let is_before = newest[number] > 0 && turns[number] == (turn + 1) & 7;
            if part.is_whole && part.head.is_last() && without != Some(place) && !is_before {
                (newest[number], turns[number]) = (part.at, turn);
            }
        }
        newest
    }

    /// The last part of a value. One that was taken away has one that ends at 0.
    fn ending(&self, pages: &impl Pages, number: u8) -> Option<Part> {
        ending(pages, *self.newest(pages, None).get(usize::from(number))?)
    }

    /// The part of this value that has this byte. It goes back from the end of the value, because a part can be there once more
    /// in two, and the second of these comes last: as long as that is not there, the whole one counts.
    fn part(&self, pages: &impl Pages, last: Head, byte: usize) -> Option<Part> {
        let mut end = last.end();
        loop {
            let (mut found, mut place) = (None, self.first());
            while let Some(part) = self.next(pages, &mut place) {
                if part.is_whole && part.head.is_of(last, end) {
                    found = Some(part);
                }
            }
            let part = found?;
            if part.head.from() <= byte {
                return Some(part);
            }
            end = part.head.from();
        }
    }

    /// Gives all bytes of a value, and says whether they could be read.
    fn each(&self, pages: &impl Pages, last: Head, take: &mut dyn FnMut(&[u8])) -> bool {
        let (mut from, mut bytes) = (0, [0; 64]);
        while from < last.end() {
            let Some(part) = self.part(pages, last, from) else { return false };
            while from < part.head.end() {
                let bytes = &mut bytes[..(part.head.end() - from).min(64)];
                if !part.read_at(pages, from, bytes) {
                    return false;
                }
                take(bytes);
                from += bytes.len();
            }
        }
        true
    }

    pub fn find(&self, pages: &impl Pages, number: u8) -> Option<Value> {
        let last = self.ending(pages, number).map(|last| last.head).filter(|last| last.end() > 0)?;
        let mut version = [0];
        self.part(pages, last, 0)?.read_at(pages, 0, &mut version).then_some(Value { last, version: version[0] })
    }

    /// Gives all its bytes, in several goes, and says whether they could be read.
    pub fn show(&self, pages: &impl Pages, value: Value, take: &mut dyn FnMut(&[u8])) -> bool {
        let mut version = 1;
        self.each(pages, value.last, &mut |bytes| take(&bytes[mem::take(&mut version)..]))
    }

    /// For a value that every store begins with, and whose reader can do neither with none nor with the one from before.
    /// It has at most `most` bytes, and is [`Key::twice`].
    pub fn insist(&self, pages: &impl Pages, key: Key, version: u8, most: usize) -> Result<Value, Unusable> {
        if self.is_damaged(pages, key) {
            return Err(Unusable::Lost);
        }
        let value = self.find(pages, key.number).ok_or(Unusable::Lost)?;
        if value.version == version && value.length() <= most { Ok(value) } else { Err(Unusable::Foreign) }
    }

    /// Whether the newest value of this number was there and is damaged by now, for whoever cannot do with the one from
    /// before, which [`Store::find`] gives then. One that was cut while it was written is not damaged: its first piece comes
    /// last, so it never counted. A damage to that piece is taken for a cut, because it looks the same. A [`Key::twice`] is
    /// for whoever cannot have that. Only what fits in one part can be asked for.
    pub fn is_damaged(&self, pages: &impl Pages, key: Key) -> bool {
        let (mut is_damaged, mut last, mut place) = (false, None, self.first());
        while let Some(part) = self.next(pages, &mut place) {
            if part.head.is_all_of(key.number) && part.head.end() <= key.longest() {
                let first = piece(pages, part.at);
                // Nothing is lost when the one right before it is the same.
                is_damaged = !part.is_whole && first != last;
                last = first;
            }
        }
        is_damaged
    }

    /// Keeps a value in the place of the one before. One that is there already is not written again. The first byte of it is
    /// its version, and counts for its length.
    pub fn keep(
        &mut self,
        pages: &mut impl Writer,
        key: Key,
        length: usize,
        source: Source<'_>,
    ) -> Result<(), Unkept> {
        if length > key.longest() {
            return Err(Unkept::TooLong);
        }
        let last = self.ending(pages.pages(), key.number).map_or(Head::default(), |last| last.head);
        let (mut from, mut differs) = (0, false);
        let is_same = last.end() == length
            && self.each(pages.pages(), last, &mut |bytes| {
                let mut new = [0; 64];
                let new = &mut new[..bytes.len()];
                differs |= !source(from, new) || new != bytes;
                from += bytes.len();
            })
            && !differs;
        let (there, turn) = if is_same { (self.copies(pages.pages(), last), 0) } else { (0, 1) };
        for _ in there..key.copies() {
            self.change(pages, Head::new(key.number, last.turn() + turn, length), source)?;
        }
        Ok(())
    }

    /// How often this one is there, one after the other, behind every other value of its number.
    fn copies(&self, pages: &impl Pages, last: Head) -> usize {
        let (mut copies, mut place) = (0, self.first());
        while let Some(part) = self.next(pages, &mut place) {
            if part.is_whole && part.head.number() == last.number() {
                copies = if part.head == last { copies + 1 } else { 0 };
            }
        }
        copies
    }

    /// The value does not count anymore. Its bytes stay in the flash until the erases that come later, or until
    /// [`Store::begin_again`].
    pub fn forget(&mut self, pages: &mut impl Writer, number: u8) -> Result<(), Unkept> {
        let Some(last) = self.ending(pages.pages(), number).filter(|last| last.head.end() > 0) else { return Ok(()) };
        self.change(pages, Head::new(number, last.head.turn() + 1, 0), &|_, _| true)
    }

    /// Whether to keep a value with so many bytes may have to erase a page first. The chip stands still for some 22 ms for
    /// that.
    pub const fn needs_erase(&self, length: usize) -> bool {
        self.doubt.is_some() || self.end + size(length) > PAGE
    }

    /// How many bytes nobody uses once `changes` are written too: each has a number and the length of its new value, which is
    /// 0 when it is to be gone. `there` is what [`Store::open`] found.
    pub fn free<P: Pages>(
        there: Option<&Self>,
        pages: &P,
        changes: impl Iterator<Item = (u8, usize)>,
    ) -> usize {
        let mut rooms = there.map_or([0; MOST + 1], |there| there.rooms(pages));
        for (number, length) in changes {
            rooms[usize::from(number)] = room(length);
        }
        Self::room::<P>().saturating_sub(rooms.iter().sum())
    }

    /// What each value takes.
    fn rooms(&self, pages: &impl Pages) -> [usize; MOST + 1] {
        self.newest(pages, None).map(|at| ending(pages, at).map_or(0, |last| room(last.head.end())))
    }

    fn change<W: Writer>(&mut self, pages: &mut W, head: Head, source: Source<'_>) -> Result<(), Unkept> {
        self.settle(pages)?;
        if self.needs_erase(head.end()) {
            let all = size(head.end()).max(room(head.end())) + self.rooms(pages.pages()).iter().sum::<usize>();
            if all > Self::room::<W::Pages>() {
                return Err(Unkept::NoRoom);
            }
            // This page may have less left than it has of values that do not count, and the next ones have to do then.
            if all > Self::room::<W::Pages>() - FULL {
                self.turn(pages, None)?;
            }
        }
        self.append(pages, head, Bytes::New(source))
    }

    /// Makes sure what the power can have cut right before the last start: the number of the page, and the last part.
    fn settle<W: Writer>(&mut self, pages: &mut W) -> Result<(), Unkept> {
        let Some(end) = self.doubt else { return Ok(()) };
        let second = start::<W::Pages>(self.page) + PIECE;
        if piece(pages.pages(), second) == Some(BLANK) {
            _ = set(pages, second, &name(self.page, self.back));
        }
        let (mut last, mut place) = (None, self.first());
        while let Some(part) = self.next(pages.pages(), &mut place) {
            last = (part.is_whole && place == end).then_some(part);
        }
        if let Some(part) = last {
            self.append(pages, part.head, Bytes::There(part))?;
        }
        self.doubt = None;
        Ok(())
    }

    /// Writes this behind all others, in more than one part when the page ends in the middle of it.
    fn append<W: Writer>(&mut self, pages: &mut W, mut head: Head, bytes: Bytes<'_>) -> Result<(), Unkept> {
        let (mut turns, mut tries) = (1, 1);
        loop {
            let room = PAGE.saturating_sub(self.end + PIECE);
            let (now, later) = match head.count() {
                count if count <= room => (head, None),
                _ if room >= SMALL => {
                    let (now, later) = head.split(room);
                    (now, Some(later))
                }
                // With one more, the page where this began would not count any more.
                _ if turns == Self::most::<W::Pages>() => return Err(Unkept::NotWritten),
                _ => {
                    turns += 1;
                    self.turn(pages, None)?;
                    continue;
                }
            };
            match (self.put(pages, now, bytes), later) {
                (Ok(()), None) => return Ok(()),
                (Ok(()), Some(later)) => head = later,
                (Err(Unkept::NotWritten), _) if tries < TRIES => tries += 1,
                (Err(why), _) => return Err(why),
            }
        }
    }

    /// Writes one part. Its first piece comes last, so nothing counts before all of it is there. A place that does not take
    /// it is left behind.
    fn put<W: Writer>(&mut self, pages: &mut W, head: Head, bytes: Bytes<'_>) -> Result<(), Unkept> {
        let (page, at) = (start::<W::Pages>(self.page), self.end);
        let mut sum = Crc::new();
        sum.add(&head.bytes());
        self.end += PIECE;
        for from in (head.from()..head.end()).step_by(PIECE) {
            let mut piece = [0; PIECE];
            let into = &mut piece[..(head.end() - from).min(PIECE)];
            match bytes {
                Bytes::New(source) if !source(from, into) => return Err(Unkept::Changed),
                Bytes::There(part) if !part.read_at(pages.pages(), from, into) => return Err(Unkept::NotWritten),
                _ => {}
            }
            sum.add(&piece);
            self.end += PIECE;
            set(pages, page + self.end - PIECE, &piece)?;
        }
        Ok(set(pages, page + at, &first(&sum, head))?)
    }

    /// Goes on with the next page, which takes the place of the oldest one. What still counts of that is written there
    /// first, and its number last, which is what makes it count. So when the power goes, all is as it was. With values to begin
    /// with, these are all there is then.
    fn turn<W: Writer>(&mut self, pages: &mut W, begins: Option<&[First<'_>]>) -> Result<(), Unkept> {
        let back = if begins.is_some() { 0 } else { (self.back + 1).min(Self::most::<W::Pages>() as u32 - 1) };
        let mut next = Self { page: self.page + 1, back, end: HEAD, doubt: None };
        let start = start::<W::Pages>(next.page);
        wipe(pages, start / PAGE)?;
        for First { key, version, value } in begins.unwrap_or_default() {
            let source = |from: usize, into: &mut [u8]| {
                let all = [*version].into_iter().chain(value.iter().copied());
                into.iter_mut().zip(all.skip(from)).for_each(|(place, byte)| *place = byte);
                true
            };
            next.put(pages, Head::new(key.number, 0, 1 + value.len()), Bytes::New(&source))?;
        }
        if begins.is_none() && back == self.back {
            // Without the part that is in doubt, the one from before it counts, and it is not certain yet which it will be.
            let newest = [None, self.doubt].map(|without| self.newest(pages.pages(), without));
            let mut place = self.first();
            while let Some(part) = self.next(pages.pages(), &mut place)
                && place.0 == self.page - back
            {
                let number = usize::from(part.head.number());
                if part.is_whole && newest.iter().any(|newest| self.counts(pages.pages(), part, newest[number])) {
                    next.put(pages, part.head, Bytes::There(part))?;
                }
            }
        }
        let name = name(next.page, back);
        let is_there = [start, start + PIECE].map(|at| set(pages, at, &name).is_ok());
        if is_there == [false; 2] {
            // It must not count later, when this page has got more values.
            _ = pages.erase(start / PAGE);
            return Err(Unkept::NotWritten);
        }
        *self = Self { doubt: self.doubt, ..next };
        Ok(())
    }

    /// Whether it is a part of the value that ends there.
    fn counts(&self, pages: &impl Pages, part: Part, end: usize) -> bool {
        let Some(last) = ending(pages, end) else { return false };
        self.part(pages, last.head, part.head.from()).is_some_and(|there| there.at == part.at)
    }
}

fn ending(pages: &impl Pages, at: usize) -> Option<Part> {
    Part::read(pages, at, usize::MAX).filter(|_| at > 0)
}

#[derive(Clone, Copy)]
enum Bytes<'s> {
    New(Source<'s>),
    /// As they are in another place.
    There(Part),
}
