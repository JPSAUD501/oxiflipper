// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_modules::{Build, Bytes, Listed, Manifest, Mover, Moves, Shelf, header, read};

use crate::{future, wait};

/// As many as the firmware's own has.
type Arena = Shelf<32>;

pub fn call() {
    resident![Arena];
    keep![build, header, Manifest::find, Listed::room, load, write, Mover::new, Mover::feed, Mover::is_done];
    keep![Arena::new, Arena::take, Arena::give_back, Arena::free];
}

fn build(hashes: &[[u8; 32]]) -> Build {
    Build::of(hashes)
}

fn load(listed: &Listed, build: Build, file: &mut Card, into: &mut [u8], base: u32) {
    future(read(listed, build, file, into, base));
}

fn write(moves: Moves, by: u32, out: &mut dyn FnMut(u16)) {
    moves.write(by, out);
}

struct Card;

impl Bytes for Card {
    type Error = u8;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, u8> {
        wait(into).await;
        wait(Ok(1)).await
    }
}
