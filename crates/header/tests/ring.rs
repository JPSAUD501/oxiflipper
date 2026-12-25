// SPDX-License-Identifier: GPL-3.0-only

//! A ring that something fills without asking, read by somebody who may be late.

use std::collections::VecDeque;

use oxiflipper_header::{Ear, Heard, Wrong};
use proptest::prelude::*;

const SIZE: usize = 16;

/// What the DMA and the interrupts of a port do.
struct Port {
    ring: [u8; SIZE],
    came: u32,
    ear: Ear<SIZE>,
}

impl Port {
    fn new() -> Self {
        Self { ring: [0; SIZE], came: 0, ear: Ear::new() }
    }

    fn left(&self) -> usize {
        SIZE - self.came as usize % SIZE
    }

    fn come(&mut self, count: u32) {
        for _ in 0..count {
            self.ring[self.came as usize % SIZE] = self.came as u8;
            self.came += 1;
            if self.left() == SIZE {
                self.ear.round();
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Event {
    Bytes(u32),
    Wrong(Wrong),
    Quiet,
    /// Bytes come between the copy and the end of the read.
    Read(u32),
}

fn event() -> impl Strategy<Value = Event> {
    let wrong = prop_oneof![Just(Wrong::Parity), Just(Wrong::Frame), Just(Wrong::Noise), Just(Wrong::Missed)];
    prop_oneof![
        4 => (0..40_u32).prop_map(Event::Bytes),
        1 => wrong.prop_map(Event::Wrong),
        1 => Just(Event::Quiet),
        6 => (0..20_u32).prop_map(Event::Read),
    ]
}

proptest! {
    /// Each byte is read as it was, or counted as lost, and what was wrong and the last pause are told in their places.
    #[test]
    fn nothing_is_lost_in_silence(events in prop::collection::vec(event(), 0..60)) {
        let mut port = Port::new();
        let mut place = 0;
        let mut marks = VecDeque::new();
        let mut quiet = None;
        for event in events.into_iter().chain([Event::Read(0); 100]) {
            match event {
                Event::Bytes(count) => port.come(count),
                Event::Wrong(what) => {
                    if marks.len() < 8 {
                        marks.push_back((port.came, what));
                    }
                    port.ear.wrong(what, port.left());
                }
                Event::Quiet => {
                    quiet = Some(port.came);
                    port.ear.quiet(port.left());
                }
                Event::Read(meanwhile) => match port.ear.next(port.left()) {
                    Some(Heard::Bytes(range)) => {
                        let copy: Vec<u8> = port.ring[range].to_vec();
                        port.come(meanwhile);
                        if port.ear.took(copy.len(), port.left()) {
                            for byte in copy {
                                prop_assert_eq!(byte, place as u8);
                                place += 1;
                            }
                            prop_assert!(marks.front().is_none_or(|&(mark, _)| mark >= place), "damage is told late");
                            prop_assert!(quiet.is_none_or(|quiet| quiet >= place), "a pause is told late");
                        }
                    }
                    Some(Heard::Late(count)) => place += count,
                    Some(Heard::Wrong(what)) => {
                        let (mark, expected) = marks.pop_front().expect("nothing was wrong");
                        prop_assert_eq!(what, expected);
                        prop_assert!(mark <= place, "it was told before its place");
                    }
                    Some(Heard::Quiet) => prop_assert!(quiet.take().is_some_and(|quiet| quiet <= place)),
                    None => prop_assert_eq!(place, port.came, "there is more, and nobody said so"),
                },
            }
        }
        prop_assert_eq!(place, port.came);
        prop_assert!(marks.is_empty());
        prop_assert_eq!(quiet, None);
    }
}

/// What a script that splits messages at the pauses gets, however late it reads.
#[test]
fn a_reader_hears_things_in_the_order_of_the_line() {
    let mut port = Port::new();
    port.come(4);
    port.ear.wrong(Wrong::Noise, port.left());
    port.come(3);
    port.ear.quiet(port.left());
    port.come(2);

    let mut told = Vec::new();
    while let Some(heard) = port.ear.next(port.left()) {
        if let Heard::Bytes(range) = &heard {
            assert!(port.ear.took(range.len(), port.left()));
        }
        told.push(heard);
    }
    let noise = Heard::Wrong(Wrong::Noise);
    assert_eq!(told, [Heard::Bytes(0..4), noise, Heard::Bytes(4..7), Heard::Quiet, Heard::Bytes(7..9)]);
}
