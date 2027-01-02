// SPDX-License-Identifier: GPL-3.0-only

//! The power goes at every single write and at every page that is erased, and every value has to be there.

use std::collections::BTreeMap;

use oxiflipper_kept::{First, Key, PAGE, Store, Unkept, Writer};

mod flash;

use flash::{Cut, Flash, PIECES, keep, value};

type Values = BTreeMap<&'static str, (u8, Vec<u8>)>;

#[derive(Clone, Copy, Debug)]
enum Change {
    Keep(&'static str, u8, usize),
    Forget(&'static str),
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
            Self::BeginAgain(name, length) => {
                values.clear();
                values.insert(name, (1, Self::value(seed, length)));
            }
        }
    }

    fn run<const COUNT: usize>(self, flash: &mut Flash<COUNT>, seed: usize) -> Result<(), Unkept> {
        self.to(&mut open(flash), flash, seed)
    }

    fn to(self, store: &mut Store, flash: &mut impl Writer, seed: usize) -> Result<(), Unkept> {
        match self {
            Self::Keep(name, version, length) => keep(store, flash, key(name), version, &Self::value(seed, length)),
            Self::Forget(name) => store.forget(flash, key(name).number),
            Self::BeginAgain(name, length) => {
                let value = Self::value(seed, length);
                store.begin_again(flash, &[First { key: key(name), version: 1, value: &value }])
            }
        }
    }
}

const NAMES: [&str; 5] = ["lock", "large", "alarms", "of a later firmware", "n"];

fn numbered(name: &str, limit: usize) -> Key {
    let at = NAMES.iter().position(|one| *one == name).expect("a name");
    Key::new(at as u8 + 1, limit).expect("a key")
}

fn key(name: &str) -> Key {
    numbered(name, 2100)
}

const FIRST: &str = "lock";

/// As the device has it, which gives a new one its first value.
fn open<const COUNT: usize>(flash: &mut Flash<COUNT>) -> Store {
    let first = First { key: key(FIRST), version: 1, value: &[0; 8] };
    Store::open(flash).unwrap_or_else(|| Store::begin(flash, first).expect("a store"))
}

fn read<const COUNT: usize>(flash: &Flash<COUNT>) -> Values {
    let Some(store) = Store::open(flash) else { return Values::new() };
    NAMES.into_iter().filter_map(|name| Some((name, value(&store, flash, key(name).number)?))).collect()
}

/// Enough to go around the pages several times, with values that go on in the next one.
fn changes() -> Vec<Change> {
    use Change::{BeginAgain, Forget, Keep};
    let round = |at: usize| {
        [
            Keep("lock", 1, 40 + at),
            Keep("large", 2, 560 + 210 * (at % 8)),
            Keep("alarms", 1, 90),
            Keep("n", 0, at % 2),
            Forget(if at.is_multiple_of(2) { "alarms" } else { "n" }),
            Keep("lock", 1, 48),
        ]
    };
    let mut changes = vec![Keep("of a later firmware", 100, 333)];
    changes.extend((0..18).flat_map(round));
    changes.extend([Keep("large", 2, 900), BeginAgain("alarms", 90), Keep("lock", 1, 30)]);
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
                assert!(NAMES.iter().all(|name| !store.is_damaged(&other, numbered(name, 400))), "{place}");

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
    cut_everywhere::<3>();
    cut_everywhere::<5>();
}

/// Nobody wants it any more, and the store goes on with what it remembers.
#[test]
fn a_change_that_is_given_up_halfway_leaves_the_store_and_the_flash_of_one_mind() {
    let mut flash = Flash::<4>::new();
    open(&mut flash);
    let mut before = read(&flash);
    for (seed, change) in changes().into_iter().enumerate() {
        let mut after = before.clone();
        change.on(&mut after, seed);
        for left in 0.. {
            let mut other = flash.clone();
            let mut store = open(&mut other);
            other.left = Some(left);
            _ = change.to(&mut store, &mut other, seed);
            let is_done = !other.is_gone;
            other.restart();
            let next = Change::Keep("n", 9, 70);
            next.to(&mut store, &mut other, seed).expect("room for it");
            let [old, new] = [&before, &after].map(|values| {
                let mut values = values.clone();
                next.on(&mut values, seed);
                values
            });
            let there = read(&other);
            assert!(there == old || there == new, "{seed} {change:?}, given up after {left}: {there:?}");
            if is_done {
                break;
            }
        }
        change.run(&mut flash, seed).expect("nobody gives it up");
        before = after;
    }
}

#[test]
fn every_page_wears_out_alike_and_slowly() {
    let mut flash = Flash::<4>::new();
    let mut store = open(&mut flash);
    for at in 0..2000 {
        let change = Change::Keep(NAMES[at % NAMES.len()], 1, 100);
        change.to(&mut store, &mut flash, at).expect("room for it");
    }
    let most = flash.erased.into_iter().max().expect("there are pages");
    assert!(flash.erased.iter().all(|one| most - one <= 1), "{:?}", flash.erased);
    // A change of 100 bytes takes 112, and five of them are written again in each round.
    assert!(most <= 2000 * 112 / (4 * (PAGE - 16 - 72) - 5 * 112) + 2, "{:?}", flash.erased);
}

#[test]
fn a_place_that_is_worn_out_is_left_behind() {
    let mut flash = Flash::<3>::new();
    // One of the two numbers of each page, and some of what comes after them.
    flash.worn.extend([0, 5, 60, PIECES + 1, PIECES + 20, 2 * PIECES + 7]);
    let mut store = open(&mut flash);
    for at in 0..60 {
        Change::Keep("lock", 1, 300).to(&mut store, &mut flash, at).expect("another place");
        assert_eq!(read(&flash)["lock"].1, Change::value(at, 300), "{at}");
    }
}

#[test]
fn what_is_damaged_is_not_taken_for_a_cut() {
    let lock = Key::new(1, 32).expect("a key");
    let mut flash = Flash::<3>::new();
    let mut store = Store::begin(&mut flash, First { key: lock, version: 1, value: &[1; 8] }).expect("a store");
    for (at, value) in [[1; 8], [2; 8]].iter().enumerate() {
        keep(&mut store, &mut flash, lock, 1, value).expect("room for it");
        // It is in the second page, after the two numbers. The first eight bytes have the sum and the head.
        let first = PIECES + 2 + 3 * at;
        let found = |flash: &Flash<3>| {
            let store = Store::open(flash).expect("it began");
            (store.find(flash, 1).is_some(), store.is_damaged(flash, lock))
        };
        assert_eq!(found(&flash), (true, false));
        for piece in first..first + 3 {
            let mut other = flash.clone();
            other.torn.insert(piece);
            assert_eq!(found(&other), (at > 0, piece > first), "{at}: {piece}");
        }
        let mut other = flash.clone();
        other.bytes[(first + 1) * 8 + 3] ^= 1;
        assert_eq!(found(&other), (at > 0, true), "{at}");
        // What is kept after it is right again.
        keep(&mut open(&mut other), &mut other, lock, 1, &[3; 8]).expect("room for it");
        assert_eq!(found(&other), (true, false));
    }
}

/// As full as the firmware may fill it, with the longest values, and the power goes again and again.
#[test]
fn a_full_store_goes_around_for_good() {
    let keys = [1, 2, 3, 4, 5, 6].map(|number| Key::new(number, if number == 1 { 32 } else { 2068 }).expect("a key"));
    let longest = keys[1].room();
    assert!(Key::rooms(&keys) + longest <= Store::room::<Flash<5>>(), "{}", Store::room::<Flash<5>>());
    let mut flash = Flash::<5>::new();
    let full = |key: Key, seed: usize| vec![seed as u8; usize::from(key.limit)];
    Store::begin(&mut flash, First { key: keys[0], version: 1, value: &full(keys[0], 0) }).expect("a store");
    let mut seeds = [0; 6];
    for round in 1..400 {
        let at = round * 5 % 7 % keys.len();
        let wanted = full(keys[at], round);
        for cut in [Some(round * 37 % 700), Some(round * 11 % 300), None] {
            (flash.left, flash.cut) = (cut, Cut::ALL[round % 4]);
            let mut store = Store::open(&flash).expect("it began");
            let done = keep(&mut store, &mut flash, keys[at], 1, &wanted);
            assert!(flash.is_gone || done.is_ok(), "{round}: {done:?}");
            flash.restart();
        }
        seeds[at] = round;
        let store = Store::open(&flash).expect("it began");
        for (key, seed) in keys.into_iter().zip(seeds).filter(|(_, seed)| *seed > 0) {
            assert_eq!(value(&store, &flash, key.number).map(|(_, bytes)| bytes), Some(full(key, seed)), "{round}");
        }
    }
}

#[test]
fn what_does_not_fit_leaves_the_value_of_before() {
    let mut flash = Flash::<3>::new();
    let mut store = open(&mut flash);
    let (small, large) = (numbered("n", 100), numbered("large", 4000));
    keep(&mut store, &mut flash, small, 1, &[1; 100]).expect("room for it");
    assert_eq!(keep(&mut store, &mut flash, small, 1, &[2; 101]), Err(Unkept::TooLong));
    keep(&mut store, &mut flash, large, 1, &[4; 3800]).expect("nearly half of the room");
    keep(&mut store, &mut flash, large, 1, &[5; 3800]).expect("in the place of the one before");
    keep(&mut store, &mut flash, numbered("alarms", 4000), 1, &[6; 600]).expect("room for it");
    assert_eq!(keep(&mut store, &mut flash, large, 1, &[7; 3800]), Err(Unkept::NoRoom));
    assert_eq!(value(&store, &flash, large.number), Some((1, vec![5; 3800])));
    assert_eq!(value(&store, &flash, small.number), Some((1, vec![1; 100])));
}

#[test]
fn what_is_free_is_what_all_values_leave() {
    let mut flash = Flash::<3>::new();
    assert_eq!(Store::free(None, &flash, [].into_iter()), Store::room::<Flash<3>>());
    let mut store = open(&mut flash);
    for at in 0..40 {
        let name = NAMES[at % NAMES.len()];
        let change = if at % 7 == 3 { Change::Forget(name) } else { Change::Keep(name, 1, at * 31 % 700) };
        change.to(&mut store, &mut flash, at).expect("room for it");
    }
    let changes = [(key("lock").number, 0), (key("large").number, 501)];
    let free = Store::free(Some(&store), &flash, changes.into_iter());
    Change::Forget("lock").to(&mut store, &mut flash, 0).expect("room for it");
    Change::Keep("large", 1, 500).to(&mut store, &mut flash, 0).expect("room for it");
    assert_eq!(Store::free(Some(&store), &flash, [].into_iter()), free);
}

/// The datasheet of the chip promises 10,000 erases of each page. What a day has is written down with the numbers in
/// docs/architecture/update.md.
#[test]
fn the_store_outlives_the_device() {
    const DAYS: usize = 100;
    const TIMES: usize = 100;
    // 30 settings are not as they came. The lock is written when it locks and when it opens.
    let day = [
        (280, 20),
        // The lock, and then the programs, the phones, the remote, who is known, the sums of the files and the logins.
        (8, 100),
        (180, 10),
        (420, 2),
        (230, 1),
        (130, 10),
        (24, 4),
        (4, 10),
    ];
    let mut flash = Flash::<5>::new();
    let mut store = open(&mut flash);
    for time in 0..DAYS * TIMES {
        for ((length, writes), number) in day.into_iter().zip(1..) {
            // Spread over the day.
            if time % (TIMES / writes) == 0 {
                let key = Key::new(number, 3000).expect("a key");
                let key = if length == 8 { key.twice() } else { key };
                keep(&mut store, &mut flash, key, 1, &Change::value(time, length)).expect("room for it");
            }
        }
    }
    let most = flash.erased.into_iter().max().expect("there are pages");
    let years = 10_000 * DAYS / most / 365;
    assert!(years > 20, "{years}");
}
