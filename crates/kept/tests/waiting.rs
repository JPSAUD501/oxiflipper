// SPDX-License-Identifier: GPL-3.0-only

//! What waits to be written, while it changes and while a person presses keys.

use std::cell::RefCell;

use embassy_futures::{poll_once, yield_now};
use oxiflipper_kept::{
    First, Key, Moment, Next, NotWritten, PAGE, Pages, Piece, Store, Ticket, Torn, Unkept, Waiting, Writer,
};
use oxiflipper_rescue::finish;

struct Flash(Vec<u8>);

impl Pages for Flash {
    const COUNT: usize = 2;

    fn read(&self, from: usize, into: &mut [u8]) -> Result<(), Torn> {
        into.copy_from_slice(&self.0[from..from + into.len()]);
        Ok(())
    }
}

impl Writer for Flash {
    type Pages = Self;

    fn pages(&self) -> &Self {
        self
    }

    async fn erase(&mut self, page: usize) -> Result<(), NotWritten> {
        self.0[page * PAGE..][..PAGE].fill(0xff);
        yield_now().await;
        Ok(())
    }

    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten> {
        self.0[piece * 8..][..8].copy_from_slice(bytes);
        yield_now().await;
        Ok(())
    }
}

type Desk = Waiting<'static, 3, 300>;

fn key(name: &'static str) -> Key<'static> {
    Key::new(name, 200).expect("a key")
}

fn put(waiting: &mut Desk, name: &'static str, value: &[u8]) -> Result<(), Unkept> {
    let mut left = value;
    waiting.keep(key(name), 1, &mut |room| {
        // Not all at once, as a text that is written line by line.
        let count = room.len().min(left.len()).min(7);
        room[..count].copy_from_slice(&left[..count]);
        left = &left[count..];
        count
    })
}

fn there(flash: &Flash, name: &'static str) -> Option<Vec<u8>> {
    let store = Store::open(flash)?;
    let value = store.find(flash, &key(name))?;
    let mut bytes = vec![0; value.len()];
    value.read(flash, 0, &mut bytes).expect("all of it");
    Some(bytes)
}

fn next(waiting: &Desk, moment: Moment) -> Ticket<'static> {
    match waiting.next(moment, |_| false) {
        Next::Write(ticket) => ticket,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_value_that_changes_while_it_is_written_is_never_half_there_and_the_newest_comes_last() {
    for polls in 0.. {
        let mut flash = Flash(vec![0xff; 2 * PAGE]);
        let first = First { key: key("settings"), version: 1, value: &[1; 90] };
        let mut store = finish(Store::begin(&mut flash, first)).expect("room for it");
        let waiting = RefCell::new(Desk::new());
        put(&mut waiting.borrow_mut(), "settings", &[1; 30]).expect("room for it");
        put(&mut waiting.borrow_mut(), "lock", &[9; 20]).expect("room for it");
        // It is the first in the line, whatever its value is by now.
        put(&mut waiting.borrow_mut(), "settings", &[2; 120]).expect("room for it");

        let ticket = next(&waiting.borrow(), Moment::default());
        assert_eq!(ticket.key().name(), "settings");
        let mut writing = Box::pin(store.keep(&mut flash, ticket.key(), 1, ticket.bytes(&waiting)));
        if (0..polls).any(|_| finish(async { poll_once(writing.as_mut()).is_ready() })) {
            assert!(polls > 10);
            break;
        }
        put(&mut waiting.borrow_mut(), "settings", &[3; 120]).expect("room for both");
        let whole = match finish(writing) {
            Err(Unkept::Changed) => vec![1; 90],
            // Only its end was missing.
            Ok(()) => vec![2; 120],
            other => panic!("{other:?} after {polls}"),
        };
        assert_eq!(there(&flash, "settings"), Some(whole), "after {polls}");
        // What was written says nothing about the one that came later.
        waiting.borrow_mut().written(&ticket);
        for name in ["settings", "lock"] {
            let newest = next(&waiting.borrow(), Moment::default());
            assert_eq!(newest.key().name(), name);
            finish(store.keep(&mut flash, newest.key(), 1, newest.bytes(&waiting))).expect("room for it");
            waiting.borrow_mut().written(&newest);
        }
        assert!(waiting.borrow().is_empty());
        assert_eq!(there(&flash, "settings"), Some(vec![3; 120]), "after {polls}");
        assert_eq!(there(&flash, "lock"), Some(vec![9; 20]), "after {polls}");
        waiting.borrow_mut().forget(key("lock")).expect("room for it");
        let forgets = next(&waiting.borrow(), Moment::default());
        assert_eq!((forgets.key().name(), forgets.length()), ("lock", None));
    }
}

#[test]
fn what_has_no_room_leaves_the_one_that_waited() {
    let mut waiting = Desk::new();
    let counts = |waiting: &Desk, name| waiting.find(&key(name)).map(|(_, bytes)| bytes.to_vec());
    put(&mut waiting, "a", &[1; 60]).expect("room for it");
    put(&mut waiting, "b", &[2; 200]).expect("as long as it can be");
    assert_eq!(put(&mut waiting, "a", &[3; 201]), Err(Unkept::NoRoom));
    assert_eq!(put(&mut waiting, "a", &[3; 41]), Err(Unkept::NoRoom));
    assert_eq!((counts(&waiting, "a"), counts(&waiting, "b")), (Some(vec![1; 60]), Some(vec![2; 200])));
    put(&mut waiting, "a", &[3; 40]).expect("room for it");
    assert_eq!((counts(&waiting, "a"), counts(&waiting, "b")), (Some(vec![3; 40]), Some(vec![2; 200])));
    let mut waiting = Desk::new();
    assert_eq!(put(&mut waiting, "a", &[3; 201]), Err(Unkept::TooLong));
}

/// Two of the longest do not fit beside each other, and a change is still never refused.
#[test]
fn the_one_of_before_gives_its_room_to_the_new_one() {
    for (length, others) in (0..=200).flat_map(|length| [(length, 0), (length, 40), (length, 100)]) {
        let mut waiting = Desk::new();
        put(&mut waiting, "a", &[1; 170]).expect("room for it");
        put(&mut waiting, "b", &vec![2; others]).expect("room for it");
        let new: Vec<_> = (0..length).map(|at| at as u8).collect();
        put(&mut waiting, "a", &new).expect("room for the longest");
        let ticket = waiting.find(&key("a")).map(|(_, bytes)| bytes.to_vec());
        assert_eq!(ticket, Some(new), "{length} beside {others}");
        assert_eq!(waiting.find(&key("b")).map(|(_, bytes)| bytes.to_vec()), Some(vec![2; others]));
        assert_eq!(waiting.each().count(), 2);
    }
}

#[test]
fn an_erase_waits_for_the_person_and_everything_waits_for_what_is_timed() {
    let mut waiting = Desk::new();
    put(&mut waiting, "long", &[1; 90]).expect("room for it");
    put(&mut waiting, "short", &[1; 5]).expect("room for it");
    let at = |now, is_timed, is_awaited| Moment { now, last_key: Some(10_000), is_timed, is_awaited };
    let what = |waiting: &Desk, moment| match waiting.next(moment, |key| key.room() > 90) {
        Next::Write(ticket) => ticket.key().name().to_owned(),
        Next::At(moment) => moment.to_string(),
        Next::Nothing => String::new(),
    };
    assert_eq!(what(&waiting, at(10_001, false, false)), "short");
    assert_eq!(what(&waiting, at(12_000, false, false)), "long");
    assert_eq!(what(&waiting, at(10_001, false, true)), "long");
    assert_eq!(what(&waiting, at(12_000, true, true)), "");
    let short = waiting.find(&key("short")).expect("it waits").0;
    waiting.written(&short);
    assert_eq!(what(&waiting, at(10_001, false, false)), "12000");
    // One that the flash does not take goes on to count, and is tried again only when somebody asks for it.
    let long = waiting.find(&key("long")).expect("it waits").0;
    waiting.refused(&long);
    assert_eq!(what(&waiting, at(12_000, false, false)), "");
    assert!(waiting.is_over() && !waiting.is_empty() && waiting.find(&key("long")).is_some());
    waiting.try_again();
    assert_eq!(what(&waiting, at(12_000, false, false)), "long");
}
