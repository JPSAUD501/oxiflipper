// SPDX-License-Identifier: GPL-3.0-only

//! A phone that sends as the phone apps do, and a device that reads when it gets to it.

use std::collections::VecDeque;

use oxiflipper_bluetooth::serial::{LONGEST, Room};
use proptest::prelude::*;

#[derive(Clone, Copy, Debug)]
enum Step {
    /// The phone sends up to this many bytes, as many as it thinks that there is room for.
    Send(u16),
    /// What the phone sent first gets to the device.
    Arrive,
    /// The device reads everything that it has.
    Read,
    /// What the device said first gets to the phone.
    Hear,
}

/// The two apps do the same with the number of [`Room`]: Android in `FSerialOverflowThrottler` and iOS in
/// `BluetoothPeripheral`. They read it when they connect, take from it what they send, and put a new one that they hear
/// in its place.
struct Phone {
    left: u32,
    heard: VecDeque<[u8; 4]>,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = prop_oneof![
        2 => (1..=LONGEST).prop_map(Step::Send),
        2 => Just(Step::Arrive),
        1 => Just(Step::Read),
        1 => Just(Step::Hear),
    ];
    proptest::collection::vec(step, 0..200)
}

proptest! {
    /// However late each side is, no byte is lost and the phone never waits for a number that does not come.
    #[test]
    fn the_phone_never_sends_too_much_and_never_waits_forever(size in 1..2000u16, steps in steps()) {
        let mut room = Room::new(size);
        let mut phone = Phone { left: u32::from_be_bytes(room.value()), heard: VecDeque::new() };
        let mut on_its_way: VecDeque<u16> = VecDeque::new();
        // In the end everything that is on its way arrives.
        let last = [Step::Arrive; 200].into_iter().chain([Step::Read, Step::Hear]);
        for step in steps.into_iter().chain(last) {
            match step {
                Step::Send(bytes) => {
                    let bytes = bytes.min(u16::try_from(phone.left).unwrap_or(u16::MAX));
                    phone.left -= u32::from(bytes);
                    on_its_way.extend((bytes > 0).then_some(bytes));
                }
                Step::Arrive => {
                    if let Some(bytes) = on_its_way.pop_front() {
                        prop_assert_eq!(room.receive(bytes), Ok(()));
                    }
                }
                Step::Read => phone.heard.extend(room.emptied()),
                Step::Hear => {
                    if let Some(value) = phone.heard.pop_front() {
                        phone.left = u32::from_be_bytes(value);
                    }
                }
            }
        }
        prop_assert!(phone.left > 0);
    }
}
