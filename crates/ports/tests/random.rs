// SPDX-License-Identifier: GPL-3.0-only

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_ports::{NoneLeft, Pool, Random};

#[test]
fn nobody_gets_what_somebody_else_has_and_an_empty_pool_gives_nothing() {
    let pool = Pool::new();
    let mut given = Vec::new();
    let mut drawn = 1..=u8::MAX;
    // How many are asked for each time, with more than there are now and then.
    for count in (1..).step_by(5).take(12) {
        let mut cx = Context::from_waker(Waker::noop());
        if let Poll::Ready(room) = pin!(pool.wants()).poll(&mut cx) {
            pool.add(&drawn.by_ref().take(room.min(20)).collect::<Vec<_>>());
        }
        let mut bytes = vec![0; count];
        match pool.fill(&mut bytes) {
            Ok(()) => given.extend(bytes),
            Err(NoneLeft) => assert!(bytes.iter().all(|byte| *byte == 0), "a part of what was asked for came"),
        }
    }
    assert!(given.len() > 100);
    assert!(!given.contains(&0), "one of them was never drawn");
    let count = given.len();
    given.sort_unstable();
    given.dedup();
    assert_eq!(given.len(), count, "two have the same one");
}
