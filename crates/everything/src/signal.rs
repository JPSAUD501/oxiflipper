// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Not;

use oxiflipper_signal::{Crc, Decoder, Encoder, Level, Manchester, Pulse, Repeat, Source, bits};

type Held = Repeat<Same, fn() -> bool>;

pub fn call() {
    keep![bits::read, bits::write, bits::reversed, Crc::of, Manchester::feed, Level::not];
    keep![Pulse::new, Pulse::low, Pulse::high, Pulse::level, Pulse::length, Pulse::is_near];
    keep![Held::new, Held::next, fill, Same::silence];
}

fn fill(held: &mut Held, pulses: &mut [Pulse]) {
    crate::future(held.fill(pulses));
}

/// The least that an encoder and a decoder can be. The real ones are in the crates of the protocols.
struct Same(Option<Pulse>);

impl Iterator for Same {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        self.0
    }
}

impl Encoder for Same {
    fn again(&mut self) {}
}

impl Decoder for Same {
    type Found = Pulse;

    fn feed(&mut self, _pulse: Pulse) -> Option<Pulse> {
        None
    }

    fn reset(&mut self) {}
}
