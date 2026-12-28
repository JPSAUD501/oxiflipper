// SPDX-License-Identifier: GPL-3.0-only

//! The power goes at every single write and at every page that is erased, and every value has to be there.

use std::collections::BTreeMap;

use embassy_futures::poll_once;
use oxiflipper_kept::{First, Key, PAGE, Store, Unkept, Writer};
use oxiflipper_rescue::finish;

mod flash;

use flash::{Cut, Flash, PIECES};

type Values = BTreeMap<&'static str, (u8, Vec<u8>)>;

#[derive(Clone, Copy, Debug)]
enum Change {
    Keep(&'static str, u8, usize),
    Forget(&'static str),
    MakeRoom,
    /// With nothing but this.
    BeginAgain(&'static str, usize),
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
            Self::BeginAgain(name, length) => {
                values.clear();
                values.insert(name, (1, Self::value(seed, length)));
            }
        }
    }

    fn run<const COUNT: usize>(self, flash: &mut Flash<COUNT>, seed: usize) -> Result<(), Unkept> {
        finish(self.to(&mut open(flash), flash, seed))
    }

    async fn to(self, store: &mut Store, flash: &mut impl Writer, seed: usize) -> Result<(), Unkept> {
        match self {
            Self::Keep(name, version, length) => {
                store.keep(flash, &key(name), version, &Self::value(seed, length)[..]).await
            }
            Self::Forget(name) => store.forget(flash, &key(name)).await,
            Self::MakeRoom => store.make_room(flash, &key("large")).await,
            Self::BeginAgain(name, length) => {
                let value = Self::value(seed, length);
                store.begin_again(flash, &[First { key: key(name), version: 1, value: &value }]).await
            }
        }
    }
}

fn key(name: &str) -> Key<'_> {
    Key::new(name, 900).expect("a key")
}

const NAMES: [&str; 5] = ["lock", "large", "alarms", "of a later firmware", "n"];

const FIRST: &str = "lock";

/// As the device has it, which gives a new one its first value.
fn open<const COUNT: usize>(flash: &mut Flash<COUNT>) -> Store {
    let first = First { key: key(FIRST), version: 1, value: &[0; 8] };
    Store::open(flash).unwrap_or_else(|| finish(Store::begin(flash, first)).expect("a store"))
}

fn read<const COUNT: usize>(flash: &Flash<COUNT>) -> Values {
    let mut values = Values::new();
    let Some(store) = Store::open(flash) else { return values };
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
    use Change::{BeginAgain, Forget, Keep, MakeRoom};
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
    changes.extend([MakeRoom, Keep("large", 2, 900), BeginAgain("alarms", 90), Keep("lock", 1, 30)]);
    changes.extend([BeginAgain("lock", 8), BeginAgain("lock", 40), Keep("n", 0, 1)]);
    changes
}

fn cut_everywhere<const COUNT: usize>() {
    let changes = changes();
    let mut flash = Flash::<COUNT>::new();
    assert_eq!(read(&flash), Values::new());
    open(&mut flash);
    let mut before = read(&flash);
    for (seed, change) in changes.iter().enumerate() {
        let mut after = before.clone();
        change.on(&mut after, seed);
        let mut whole = flash.clone();
        whole.writes = 0;
        change.run(&mut whole, seed).expect("nobody cuts it");
        assert_eq!(read(&whole), after, "{seed} {change:?}");

        for cut in Cut::ALL {
            for at in 0..whole.writes {
                let place = format!("{seed} {change:?}, {cut:?} at {at}");
                let mut other = flash.clone();
                (other.left, other.cut) = (Some(at), cut);
                _ = change.run(&mut other, seed);
                assert!(other.is_gone, "{place}");
                other.restart();
                let there = read(&other);
                assert!(there == before || there == after, "{place}: {there:?}");
                let store = Store::open(&other).expect("it began");
                assert!(NAMES.iter().all(|name| (0..3).all(|version| !store.is_damaged(&other, &key(name), version))));

                // Somebody else's value is written next, and holds whatever becomes of the one that was cut.
                let next = Change::Keep("n", 9, 70);
                next.run(&mut other, seed).unwrap_or_else(|error| panic!("{place}: {error:?}"));
                other.fade();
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
    open(&mut flash);
    let mut before = read(&flash);
    for (seed, change) in changes().into_iter().enumerate() {
        let mut after = before.clone();
        change.on(&mut after, seed);
        for turns in 0.. {
            let mut other = flash.clone();
            let mut store = open(&mut other);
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
    let mut store = open(&mut flash);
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
    let mut store = open(&mut flash);
    for at in 0..60 {
        finish(store.keep(&mut flash, &key("lock"), 1, &Change::value(at, 300)[..])).expect("another place");
        assert_eq!(read(&flash)["lock"].1, Change::value(at, 300), "{at}");
    }
}

#[test]
fn what_is_damaged_is_not_taken_for_a_cut() {
    let lock = Key::new("a passcode", 32).expect("a key");
    let mut flash = Flash::<2>::new();
    let mut store = finish(Store::begin(&mut flash, First { key: lock, version: 1, value: &[1; 8] })).expect("a store");
    for (at, value) in [[1; 8], [2; 8]].iter().enumerate() {
        finish(store.keep(&mut flash, &lock, 1, &value[..])).expect("room for it");
        // After the two numbers. The first eight bytes have the length and the sum, and the name begins after them.
        let first = 2 + 4 * at;
        let found = |flash: &Flash<2>| {
            let store = Store::open(flash).expect("it began");
            (store.find(flash, &lock).is_some(), store.is_damaged(flash, &lock, 1))
        };
        assert_eq!(found(&flash), (true, false));
        for piece in first..first + 4 {
            let mut other = flash.clone();
            other.torn.insert(piece);
            assert_eq!(found(&other), (at > 0, piece > first), "{at}: {piece}");
        }
        let mut other = flash.clone();
        other.bytes[(first + 2) * 8 + 3] ^= 1;
        assert_eq!(found(&other), (at > 0, true), "{at}");
        // What is kept after it is right again.
        finish(open(&mut other).keep(&mut other, &lock, 1, &[3; 8][..])).expect("room for it");
        assert_eq!(found(&other), (true, false));
    }
}

#[test]
fn what_does_not_fit_leaves_the_value_of_before() {
    let mut flash = Flash::<2>::new();
    let mut store = open(&mut flash);
    let small = Key::new("small", 100).expect("a key");
    let large = Key::new("large", 5000).expect("a key");
    // The room for all is without the first one.
    finish(store.forget(&mut flash, &key(FIRST))).expect("it is there");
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
    assert_eq!(Store::free(None, &flash, [].into_iter()), Store::room::<Flash<2>>());
    let mut store = open(&mut flash);
    for at in 0..40 {
        let name = NAMES[at % NAMES.len()];
        let change = if at % 7 == 3 { Change::Forget(name) } else { Change::Keep(name, 1, at * 31 % 700) };
        finish(change.to(&mut store, &mut flash, at)).expect("room for it");
    }
    let free = Store::free(Some(&store), &flash, [("lock", None), ("large", Some(500))].into_iter());
    finish(Change::Forget("lock").to(&mut store, &mut flash, 0)).expect("room for it");
    finish(Change::Keep("large", 1, 500).to(&mut store, &mut flash, 0)).expect("room for it");
    assert_eq!(Store::free(Some(&store), &flash, [].into_iter()), free);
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
    let mut store = open(&mut flash);
    for time in 0..DAYS * TIMES {
        for (name, length, writes) in day {
            // Spread over the day.
            if time % (TIMES / writes) == 0 {
                let key = Key::new(name, 3000).expect("a key");
                let key = if name == "lock" { key.twice() } else { key };
                finish(store.keep(&mut flash, &key, 1, &Change::value(time, length)[..])).expect("room for it");
            }
        }
    }
    let most = flash.erased.into_iter().max().expect("there are pages");
    let years = 10_000 * DAYS / most / 365;
    assert!(years > 20, "{years}");
}
