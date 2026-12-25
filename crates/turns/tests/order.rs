// SPDX-License-Identifier: GPL-3.0-only

use std::{cell::RefCell, collections::VecDeque, future::pending};

use embassy_futures::poll_once;
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use oxiflipper_turns::{Rest, Turns};

#[derive(Default)]
struct Part {
    is_in_use: bool,
}

impl Rest for Part {
    fn rest(&mut self) {
        self.is_in_use = false;
    }
}

#[test]
fn the_one_who_asked_first_is_next() {
    let turns = Turns::<NoopRawMutex, _>::new(Part::default());
    let had = RefCell::new(Vec::new());
    let job = async |name| {
        let mut part = turns.take().await;
        assert!(!part.is_in_use, "{name} got a part that was not at rest");
        part.is_in_use = true;
        had.borrow_mut().push(name);
        pending::<()>().await;
    };

    let mut jobs = VecDeque::from(["first", "gives up", "second", "third"].map(|name| Box::pin(job(name))));
    for job in &mut jobs {
        assert!(poll_once(job).is_pending());
    }
    jobs.remove(1);
    while jobs.pop_front().is_some() {
        assert_eq!(turns.try_take().is_some(), jobs.is_empty(), "who waits comes before somebody new");
        // The last one looks first, and still has to wait.
        for job in jobs.iter_mut().rev() {
            assert!(poll_once(job).is_pending());
        }
    }
    assert_eq!(*had.borrow(), ["first", "second", "third"]);
}
