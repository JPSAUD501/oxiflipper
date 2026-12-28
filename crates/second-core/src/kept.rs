// SPDX-License-Identifier: GPL-3.0-only

//! The bytes of a value in the store. There is one of each for all values.

use oxiflipper_ports::{Store, Unkept};

/// Copies what is kept from this place on, and says how much.
#[inline(never)]
pub(crate) fn read(store: &dyn Store, name: &str, from: usize, into: &mut [u8]) -> usize {
    let (mut at, mut length) = (0, 0);
    store.show(name, &mut |piece| {
        let new = piece.get((from + length).saturating_sub(at)..).unwrap_or_default();
        let room = into.get_mut(length..).unwrap_or_default();
        length += room.iter_mut().zip(new).map(|(to, from)| *to = *from).count();
        at += piece.len();
    });
    length
}

/// Keeps these, one after another.
#[inline(never)]
pub(crate) fn keep(store: &dyn Store, name: &str, parts: &[&[u8]]) -> Result<(), Unkept> {
    let mut bytes = parts.iter().copied().flatten();
    store.keep(name, &mut |room| room.iter_mut().zip(&mut bytes).map(|(to, from)| *to = *from).count())
}
