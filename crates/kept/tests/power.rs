// SPDX-License-Identifier: GPL-3.0-only

//! The power goes at every single write and at every page that is erased, and every value has to be there.

use std::collections::{BTreeMap, BTreeSet};

use embassy_futures::{poll_once, yield_now};
use oxiflipper_kept::{Key, NotWritten, PAGE, Pages, Piece, Store, Torn, Unkept, Writer};
use oxiflipper_rescue::finish;

const PIECES: usize = PAGE / size_of::<Piece>();

/// How the flash is after the power went in the middle of something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cut {
    /// It was not begun.
    Before,
    /// What is there cannot be read. For an erase, that is all of the page.
    Torn,
    /// It reads as if nothing was written, but takes no other write. For an erase, it reads as if it was done.
    Hidden,
    /// It reads as if it was done, and at the start after the next one it cannot be read anymore.
    Fading,
}

/// So many pages of flash.
#[derive(Clone)]
struct Flash<const COUNT: usize> {
    bytes: Vec<u8>,
    torn: BTreeSet<usize>,
    hidden: BTreeSet<usize>,
    fading: BTreeSet<usize>,
    /// Places that take no write anymore.
    worn: BTreeSet<usize>,
    erased: [usize; COUNT],
    /// The power goes after so many of them.
    left: Option<usize>,
    cut: Cut,
    is_gone: bool,
    writes: usize,
}

impl<const COUNT: usize> Flash<COUNT> {
    /// With what somebody's program left there.
    fn new() -> Self {
        Self {
            bytes: (0..COUNT * PAGE).map(|at| (at * 31 / 8) as u8).collect(),
            torn: BTreeSet::new(),
            hidden: BTreeSet::new(),
            fading: BTreeSet::new(),
            worn: BTreeSet::new(),
            erased: [0; COUNT],
            left: None,
            cut: Cut::Before,
            is_gone: false,
            writes: 0,
        }
    }

    fn restart(&mut self) {
        (self.left, self.is_gone) = (None, false);
    }

    /// True when it goes now.
    fn goes(&mut self) -> Result<bool, NotWritten> {
        if self.is_gone {
            return Err(NotWritten);
        }
        self.writes += 1;
        self.is_gone = self.left == Some(0);
        self.left = self.left.map(|left| left.saturating_sub(1));
        Ok(self.is_gone)
    }
}

impl<const COUNT: usize> Pages for Flash<COUNT> {
    const COUNT: usize = COUNT;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        if self.torn.range(from / 8..(from + into.len()).div_ceil(8)).next().is_some() {
            return Err(Torn);
        }
        into.copy_from_slice(&self.bytes[from..from + into.len()]);
        Ok(())
    }
}

impl<const COUNT: usize> Writer for Flash<COUNT> {
    type Pages = Self;

    fn pages(&self) -> &Self {
        self
    }

    async fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        let pieces = page * PIECES..(page + 1) * PIECES;
        let goes = self.goes()?;
        self.erased[page] += 1;
        match self.cut {
            Cut::Before if goes => return Err(NotWritten),
            Cut::Torn if goes => {
                self.torn.extend(pieces);
                return Err(NotWritten);
            }
            _ => {}
        }
        for marks in [&mut self.torn, &mut self.hidden, &mut self.fading] {
            marks.retain(|piece| !pieces.contains(piece));
        }
        self.bytes[pieces.start * 8..pieces.end * 8].fill(0xff);
        if goes {
            self.hidden.extend(pieces);
            return Err(NotWritten);
        }
        // As on the device, where others have a turn after each.
        yield_now().await;
        Ok(())
    }

    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        let place = piece * 8..piece * 8 + 8;
        let is_erased = self.bytes[place.clone()] == [0xff; 8] && !self.torn.contains(&piece);
        assert!(is_erased || self.is_gone, "piece {piece} is written twice");
        if self.goes()? {
            match self.cut {
                Cut::Before => {}
                Cut::Torn => _ = self.torn.insert(piece),
                Cut::Hidden => _ = self.hidden.insert(piece),
                Cut::Fading => {
                    self.bytes[place].copy_from_slice(bytes);
                    self.fading.insert(piece);
                }
            }
            return Err(NotWritten);
        }
        if self.hidden.remove(&piece) || self.worn.contains(&piece) {
            self.torn.insert(piece);
            return Err(NotWritten);
        }
        self.bytes[place].copy_from_slice(bytes);
        yield_now().await;
        Ok(())
    }
}

type Values = BTreeMap<&'static str, (u8, Vec<u8>)>;

#[derive(Clone, Copy, Debug)]
enum Change {
    Keep(&'static str, u8, usize),
    Forget(&'static str),
    MakeRoom,
    Clear,
}

impl Change {
    /// Values of which some look like flash that was erased.
    fn value(seed: usize, length: usize) -> Vec<u8> {
        (0..length).map(|at| if at / 24 % 2 == 1 { 0xff } else { (seed * 7 + at) as u8 }).collect()
    }

    fn on(self, values: &mut Values, seed: usize) {
        match self {
            Self::Keep(name, version, length) => _ = values.insert(name, (version, Self::value(seed, length))),
            Self::Forget(name) => _ = values.remove(name),
            Self::MakeRoom => {}
            Self::Clear => values.clear(),
        }
    }

    fn run<const COUNT: usize>(self, flash: &mut Flash<COUNT>, seed: usize) -> Result<(), Unkept> {
        finish(self.to(&mut Store::open(flash), flash, seed))
    }

    async fn to(self, store: &mut Store, flash: &mut impl Writer, seed: usize) -> Result<(), Unkept> {
        match self {
            Self::Keep(name, version, length) => {
                store.keep(flash, &key(name), version, &Self::value(seed, length)[..]).await
            }
            Self::Forget(name) => store.forget(flash, &key(name)).await,
            Self::MakeRoom => store.make_room(flash, &key("large")).await,
            Self::Clear => store.clear(flash).await.map_err(Unkept::from),
        }
    }
}

fn key(name: &str) -> Key<'_> {
    Key::new(name, 900).expect("a key")
}

const NAMES: [&str; 5] = ["lock", "large", "alarms", "of a later firmware", "n"];

fn read<const COUNT: usize>(flash: &Flash<COUNT>) -> Values {
    let store = Store::open(flash);
    let mut values = Values::new();
    for name in NAMES {
        if let Some(value) = store.find(flash, &key(name)) {
            let mut bytes = vec![0; value.len()];
            assert_eq!(value.read(flash, 0, &mut bytes), Ok(bytes.len()));
            values.insert(name, (value.version(), bytes));
        }
    }
    values
}

/// Enough to go from one half to the other several times.
fn changes() -> Vec<Change> {
    use Change::{Clear, Forget, Keep, MakeRoom};
    let round = |at: usize| {
        [
            Keep("lock", 1, 40 + at),
            Keep("large", 2, 560 + 30 * (at % 7)),
            Keep("alarms", 1, 90),
            Keep("n", 0, at % 2),
            Forget(if at.is_multiple_of(2) { "alarms" } else { "n" }),
            Keep("lock", 1, 48),
        ]
    };
    let mut changes = vec![Keep("of a later firmware", 200, 333)];
    changes.extend((0..18).flat_map(round));
    changes.extend([MakeRoom, Keep("large", 2, 900), Clear, Keep("lock", 1, 30)]);
    changes
}

fn cut_everywhere<const COUNT: usize>() {
    let changes = changes();
    let mut flash = Flash::<COUNT>::new();
    let mut before = Values::new();
    assert_eq!(read(&flash), before);
    for (seed, change) in changes.iter().enumerate() {
        let mut after = before.clone();
        change.on(&mut after, seed);
        let mut whole = flash.clone();
        whole.writes = 0;
        change.run(&mut whole, seed).expect("nobody cuts it");
        assert_eq!(read(&whole), after, "{seed} {change:?}");

        for cut in [Cut::Before, Cut::Torn, Cut::Hidden, Cut::Fading] {
            for at in 0..whole.writes {
                let place = format!("{seed} {change:?}, {cut:?} at {at}");
                let mut other = flash.clone();
                (other.left, other.cut) = (Some(at), cut);
                _ = change.run(&mut other, seed);
                assert!(other.is_gone, "{place}");
                other.restart();
                let there = read(&other);
                assert!(there == before || there == after, "{place}: {there:?}");

                // Somebody else's value is written next, and holds whatever becomes of the one that was cut.
                let next = Change::Keep("n", 9, 70);
                next.run(&mut other, seed).unwrap_or_else(|error| panic!("{place}: {error:?}"));
                let fading = std::mem::take(&mut other.fading);
                other.torn.extend(fading);
                let there = read(&other);
                let [old, new] = [&before, &after].map(|values| {
                    let mut values = values.clone();
                    next.on(&mut values, seed);
                    values
                });
                assert!(there == old || there == new, "{place}, and after that: {there:?}");
                change.run(&mut other, seed).unwrap_or_else(|error| panic!("{place}: {error:?}"));
            }
        }
        (flash, before) = (whole, after);
    }
    assert!(flash.erased.iter().all(|count| *count >= 2), "{:?}", flash.erased);
}

#[test]
fn a_cut_at_any_write_leaves_the_old_value_or_the_new_one_and_every_other() {
    cut_everywhere::<2>();
    cut_everywhere::<4>();
}

/// Nobody waits for the end, and the store goes on with what it remembers of that.
#[test]
fn a_change_that_is_dropped_halfway_leaves_the_store_and_the_flash_of_one_mind() {
    let mut flash = Flash::<2>::new();
    let mut before = Values::new();
    for (seed, change) in changes().into_iter().enumerate() {
        let mut after = before.clone();
        change.on(&mut after, seed);
        for turns in 0.. {
            let mut other = flash.clone();
            let mut store = Store::open(&other);
            let mut dropped = Box::pin(change.to(&mut store, &mut other, seed));
            let is_done = (0..=turns).any(|_| poll_once(dropped.as_mut()).is_ready());
            drop(dropped);
            let next = Change::Keep("n", 9, 70);
            finish(next.to(&mut store, &mut other, seed)).expect("room for it");
            let [old, new] = [&before, &after].map(|values| {
                let mut values = values.clone();
                next.on(&mut values, seed);
                values
            });
            let there = read(&other);
            assert!(there == old || there == new, "{seed} {change:?}, dropped after {turns}: {there:?}");
            if is_done {
                break;
            }
        }
        change.run(&mut flash, seed).expect("nobody drops it");
        before = after;
    }
}

#[test]
fn every_page_wears_out_alike_and_slowly() {
    let mut flash = Flash::<4>::new();
    let mut store = Store::open(&flash);
    for at in 0..2000 {
        let name = NAMES[at % NAMES.len()];
        finish(store.keep(&mut flash, &key(name), 1, &Change::value(at, 100)[..])).expect("room for it");
    }
    let [first, .., last] = flash.erased;
    // A change of 100 bytes takes 120 to 136 of the 8 KB that are erased for all of them.
    assert!(first - last <= 1 && first < 2000 * 136 / (2 * PAGE - 5 * 136) / 2 + 2, "{:?}", flash.erased);
}

#[test]
fn a_place_that_is_worn_out_is_left_behind() {
    let mut flash = Flash::<2>::new();
    // One of the two numbers of each half, and some of what comes after them.
    flash.worn.extend([0, 5, 60, PIECES + 1, PIECES + 20]);
    let mut store = Store::open(&flash);
    for at in 0..60 {
        finish(store.keep(&mut flash, &key("lock"), 1, &Change::value(at, 300)[..])).expect("another place");
        assert_eq!(read(&flash)["lock"].1, Change::value(at, 300), "{at}");
    }
}

#[test]
fn what_does_not_fit_leaves_the_value_of_before() {
    let mut flash = Flash::<2>::new();
    let mut store = Store::open(&flash);
    let small = Key::new("small", 100).expect("a key");
    let large = Key::new("large", 5000).expect("a key");
    finish(store.keep(&mut flash, &small, 1, &[1; 100][..])).expect("room for it");
    assert_eq!(finish(store.keep(&mut flash, &small, 1, &[2; 101][..])), Err(Unkept::TooLong));
    let rest = Store::room::<Flash<2>>() - small.room();
    assert_eq!(finish(store.keep(&mut flash, &large, 1, &vec![3; rest][..])), Err(Unkept::NoRoom));
    let most = rest - 16;
    finish(store.keep(&mut flash, &large, 1, &vec![4; most][..])).expect("all of the room");
    finish(store.keep(&mut flash, &large, 1, &vec![5; most][..])).expect("in the place of the one before");
    assert_eq!(store.find(&flash, &large).map(|value| value.len()), Some(most));
    assert_eq!(store.find(&flash, &small).map(|value| value.len()), Some(100));
}

#[test]
fn what_is_free_is_what_still_fits() {
    let mut flash = Flash::<2>::new();
    let mut store = Store::open(&flash);
    assert_eq!(store.free(&flash, [].into_iter()), Store::room::<Flash<2>>());
    for at in 0..40 {
        let name = NAMES[at % NAMES.len()];
        let change = if at % 7 == 3 { Change::Forget(name) } else { Change::Keep(name, 1, at * 31 % 700) };
        finish(change.to(&mut store, &mut flash, at)).expect("room for it");
    }
    let free = store.free(&flash, [("lock", None), ("large", Some(500))].into_iter());
    finish(Change::Forget("lock").to(&mut store, &mut flash, 0)).expect("room for it");
    finish(Change::Keep("large", 1, 500).to(&mut store, &mut flash, 0)).expect("room for it");
    assert_eq!(store.free(&flash, [].into_iter()), free);
    let last = Key::new("last one", PAGE).expect("a key");
    // Its name and what a change begins with take 16.
    let rest = Change::value(0, free - 15);
    assert_eq!(finish(store.keep(&mut flash, &last, 1, &rest[..])), Err(Unkept::NoRoom));
    finish(store.keep(&mut flash, &last, 1, &rest[1..])).expect("all that is free");
}

/// The datasheet of the chip promises 10,000 erases of each page. What a day has is written down with the numbers in
/// docs/architecture/update.md.
#[test]
fn the_store_outlives_the_device() {
    const DAYS: usize = 100;
    const TIMES: usize = 100;
    // 30 settings are not as they came. The lock is written when it locks and when it opens.
    let day = [
        ("settings", 280, 20),
        ("lock", 8, 100),
        ("programs", 180, 10),
        ("bluetooth.phones", 420, 2),
        ("bluetooth.remote", 230, 1),
        ("bluetooth.known", 130, 10),
        ("bluetooth.card", 24, 4),
        ("logins", 4, 10),
    ];
    let mut flash = Flash::<6>::new();
    let mut store = Store::open(&flash);
    for time in 0..DAYS * TIMES {
        for (name, length, writes) in day {
            // Spread over the day.
            if time % (TIMES / writes) == 0 {
                let key = Key::new(name, 3000).expect("a key");
                finish(store.keep(&mut flash, &key, 1, &Change::value(time, length)[..])).expect("room for it");
            }
        }
    }
    let most = flash.erased.into_iter().max().expect("there are pages");
    let years = 10_000 * DAYS / most / 365;
    assert!(years > 20, "{years}");
}
