// SPDX-License-Identifier: GPL-3.0-only

//! What waits to be written, while it changes.

use std::cell::{Cell, RefCell};

use oxiflipper_kept::{First, Key, Store, Ticket, Unkept, Waiting};

mod flash;

use flash::{Flash, value};

type Desk = Waiting<312>;

const SETTINGS: u8 = 1;
const LOCK: u8 = 2;

fn key(number: u8) -> Key {
    Key::new(number, 200).expect("a key")
}

fn put(waiting: &mut Desk, number: u8, value: &[u8]) -> Result<(), Unkept> {
    let mut left = value;
    waiting.keep(key(number), 1, &mut |room| {
        // Not all at once, as a text that is written line by line.
        let count = room.len().min(left.len()).min(7);
        room[..count].copy_from_slice(&left[..count]);
        left = &left[count..];
        count
    })
}

fn next(waiting: &Desk) -> Ticket {
    waiting.each().next().expect("it waits")
}

/// Without the version.
fn there(waiting: &Desk, number: u8) -> Option<Vec<u8>> {
    waiting.show(number).map(|bytes| bytes[1..].to_vec())
}

#[test]
fn a_value_that_changes_while_it_is_written_is_never_half_there_and_the_newest_comes_last() {
    for reads in 0_usize.. {
        let mut flash = Flash::<3>::new();
        let first = First { key: key(SETTINGS), version: 1, value: &[1; 90] };
        let mut store = Store::begin(&mut flash, first).expect("room for it");
        let waiting = RefCell::new(Desk::new());
        put(&mut waiting.borrow_mut(), SETTINGS, &[2; 120]).expect("room for it");
        put(&mut waiting.borrow_mut(), LOCK, &[9; 20]).expect("room for it");

        let (ticket, left) = (next(&waiting.borrow()), Cell::new(reads));
        assert_eq!(ticket.number, SETTINGS);
        let done = store.keep(&mut flash, key(SETTINGS), ticket.length.into(), &|from, into| {
            if left.get() == 0 {
                put(&mut waiting.borrow_mut(), SETTINGS, &[3; 120]).expect("room for both");
            }
            left.set(left.get().wrapping_sub(1));
            waiting.borrow().read(ticket, from, into)
        });
        if left.get() < usize::MAX / 2 {
            assert!(reads > 10);
            break;
        }
        assert_eq!(done, Err(Unkept::Changed));
        assert_eq!(value(&store, &flash, SETTINGS), Some((1, vec![1; 90])), "after {reads}");
        // What was written says nothing about the one that came later.
        waiting.borrow_mut().written(ticket, true);
        for number in [LOCK, SETTINGS] {
            let newest = next(&waiting.borrow());
            assert_eq!(newest.number, number);
            let source = |from: usize, into: &mut [u8]| waiting.borrow().read(newest, from, into);
            store.keep(&mut flash, key(number), newest.length.into(), &source).expect("room for it");
            waiting.borrow_mut().written(newest, true);
        }
        assert!(waiting.borrow().each().next().is_none());
        assert_eq!(value(&store, &flash, SETTINGS), Some((1, vec![3; 120])), "after {reads}");
        assert_eq!(value(&store, &flash, LOCK), Some((1, vec![9; 20])), "after {reads}");
        waiting.borrow_mut().forget(LOCK).expect("room for it");
        let forgets = next(&waiting.borrow());
        assert_eq!((forgets.number, forgets.length), (LOCK, 0));
    }
}

#[test]
fn what_has_no_room_leaves_the_one_that_waited() {
    let mut waiting = Desk::new();
    put(&mut waiting, 1, &[1; 60]).expect("room for it");
    put(&mut waiting, 2, &[2; 200]).expect("as long as it can be");
    assert_eq!(put(&mut waiting, 1, &[3; 201]), Err(Unkept::NoRoom));
    assert_eq!(put(&mut waiting, 1, &[3; 38]), Err(Unkept::NoRoom));
    assert_eq!((there(&waiting, 1), there(&waiting, 2)), (Some(vec![1; 60]), Some(vec![2; 200])));
    put(&mut waiting, 1, &[3; 37]).expect("room for it");
    assert_eq!((there(&waiting, 1), there(&waiting, 2)), (Some(vec![3; 37]), Some(vec![2; 200])));
    let mut waiting = Desk::new();
    assert_eq!(put(&mut waiting, 1, &[3; 201]), Err(Unkept::TooLong));
}

/// Two of the longest do not fit beside each other, and a change is still never refused.
#[test]
fn the_one_of_before_gives_its_room_to_the_new_one() {
    for (length, others) in (0..=200).flat_map(|length| [(length, 0), (length, 40), (length, 100)]) {
        let mut waiting = Desk::new();
        put(&mut waiting, 1, &[1; 170]).expect("room for it");
        put(&mut waiting, 2, &vec![2; others]).expect("room for it");
        let new: Vec<_> = (0..length).map(|at| at as u8).collect();
        put(&mut waiting, 1, &new).expect("room for the longest");
        assert_eq!(there(&waiting, 1), Some(new), "{length} beside {others}");
        assert_eq!(there(&waiting, 2), Some(vec![2; others]));
        assert_eq!(waiting.each().count(), 2);
    }
}

#[test]
fn one_that_the_flash_did_not_take_goes_on_to_count() {
    let mut waiting = Desk::new();
    put(&mut waiting, 1, &[1; 90]).expect("room for it");
    put(&mut waiting, 2, &[1; 5]).expect("room for it");
    let long = next(&waiting);
    waiting.written(long, false);
    let refused = |waiting: &Desk| waiting.each().map(|ticket| ticket.is_refused).collect::<Vec<_>>();
    assert_eq!((refused(&waiting), there(&waiting, 1)), (vec![true, false], Some(vec![1; 90])));
    waiting.try_again();
    assert_eq!(refused(&waiting), [false, false]);
    put(&mut waiting, 1, &[2; 3]).expect("room for it");
    waiting.written(long, true);
    assert_eq!(there(&waiting, 1), Some(vec![2; 3]));
}
