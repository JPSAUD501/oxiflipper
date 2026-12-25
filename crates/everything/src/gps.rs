// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_gps::{Position, Receiver, SPEEDS, Sentence};

pub fn call() {
    keep![Receiver::new, Receiver::default, Receiver::feed, Receiver::here, Receiver::heard_at];
    keep![Sentence::read, Position::way_to];
    core::hint::black_box(&SPEEDS);
}
