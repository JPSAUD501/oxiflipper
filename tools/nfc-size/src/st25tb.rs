// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;

use oxiflipper_nfc::{Frame, Protocol};
use oxiflipper_st25tb::{Chip, Loading, Place, Reading, Writing};

use super::{be, keep, put, read};

pub fn run(text: &[u8], frame: &Frame) {
    if cfg!(feature = "readers") {
        let mut reader = oxiflipper_st25tb::Reader::new(Reading::default());
        read(&mut reader);
        if let Some(memory) = reader.into_dialog().into_memory() {
            put(&memory);
            if cfg!(feature = "facts") {
                black_box((memory.counters(), memory.is_locked(black_box(3))));
                memory.missing().for_each(|place| {
                    black_box(place);
                });
            }
        }
    }
    if cfg!(feature = "writers") {
        let wanted = black_box(Loading::default().into_memory());
        let mut reader = oxiflipper_st25tb::Reader::new(Writing::new(wanted, black_box([Place::System])));
        read(&mut reader);
        let writing = reader.into_dialog();
        writing.done().chain(writing.refused()).chain(writing.left()).for_each(|place| {
            black_box(place);
        });
    }
    if cfg!(feature = "family-files") {
        keep(text, Protocol::St25tb, |card: &Loading| Some(card.memory().clone()));
    }
    if cfg!(feature = "family-cards") {
        be(Chip::new(Loading::default().into_memory()), frame);
    }
}
