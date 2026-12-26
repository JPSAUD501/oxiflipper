// SPDX-License-Identifier: GPL-3.0-only

//! What programs get when they ask, on a card in memory.

mod areas;
#[path = "../../../storage/tests/files/card.rs"]
#[allow(dead_code, reason = "the tests of the files use the rest")]
mod card;
mod commands;
mod fake;
mod messages;
mod momentum;
mod script;
mod world;

use std::{
    future::{Future, poll_fn},
    pin::pin,
};

use card::{Image, run, run_for};

/// As a computer wrote them, with files of their own.
const FAT32: &[u8] = include_bytes!("../../../storage/tests/files/cards/fat32.card");
const EXFAT: &[u8] = include_bytes!("../../../storage/tests/files/cards/exfat.card");

fn cards() -> [Image; 2] {
    [FAT32, EXFAT].map(Image::load)
}

/// Runs one future after another, and drops the one that needs a poll more than are left. After that they run to their
/// end.
fn run_within<T>(polls: &mut Option<usize>, future: impl Future<Output = T>) -> Option<T> {
    let Some(left) = *polls else { return Some(run(future)) };
    let mut future = pin!(future);
    let mut used = 0;
    let counted = poll_fn(|context| {
        used += 1;
        future.as_mut().poll(context)
    });
    let done = run_for(left, counted);
    *polls = done.is_some().then_some(left - used);
    done
}
