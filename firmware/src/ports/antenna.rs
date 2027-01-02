// SPDX-License-Identifier: GPL-3.0-only

//! The antenna for the parts of the area of cards, whose code comes from the SD card. The waits with the driver in them are
//! made here, and a part only gets one that has begun.

use core::alloc::Layout;

use oxiflipper_firmware_modules::{Antenna as Lends, Begun};
use oxiflipper_nfc::{Card, Reader};
use oxiflipper_ports::{Guise, Near, NearFault, Permit};

use super::near::{self, Parts};
use crate::arena::{Arena, Block};

pub struct Antenna<'b> {
    near: near::Antenna<'b>,
    /// Where a wait goes on. There is one at a time, because each has the antenna.
    place: Block<'b>,
}

impl<'b> Antenna<'b> {
    /// The memory for a wait. It is taken first, so that nobody finds out that there is none with a card on the back.
    pub fn place(arena: &'b Arena) -> Option<Block<'b>> {
        arena.block_beside(ROOM)
    }

    /// `place` is an [`Antenna::place`].
    pub fn new(parts: Parts<'b>, place: Block<'b>) -> Self {
        Self { near: near::Antenna::new(parts), place }
    }
}

impl Lends for Antenna<'_> {
    fn talk<'t>(&'t mut self, reader: &'t mut dyn Reader) -> Begun<'t, Result<(), NearFault>> {
        let Self { near, place } = self;
        begin(place, || talk(near, reader))
    }

    fn act<'t>(
        &'t mut self,
        permit: &'t dyn Permit,
        guise: &'t Guise,
        card: &'t mut (dyn Card + Send),
    ) -> Begun<'t, NearFault> {
        let Self { near, place } = self;
        begin(place, || act(near, (permit, guise, card)))
    }
}

type Disguise<'t> = (&'t dyn Permit, &'t Guise, &'t mut (dyn Card + Send));

async fn talk(near: &mut near::Antenna<'_>, reader: &mut dyn Reader) -> Result<(), NearFault> {
    near.talk(reader).await
}

async fn act(near: &mut near::Antenna<'_>, (permit, guise, card): Disguise<'_>) -> NearFault {
    /// [`Near`] knows the type of who allows it, and what comes from a part has none.
    struct Allowed<'t>(&'t dyn Permit);
    impl Permit for Allowed<'_> {}

    near.act(&Allowed(permit), guise, card).await
}

/// What the larger of the two waits takes.
const ROOM: Layout = {
    /// Nobody can write down the type of a future, but the compiler can find it out.
    const fn of<N, W, F: Future>(_: fn(N, W) -> F) -> Layout {
        Layout::new::<F>()
    }
    const fn larger(one: usize, other: usize) -> usize {
        if one > other { one } else { other }
    }
    let (talk, act) = (of(talk), of(act));
    match Layout::from_size_align(larger(talk.size(), act.size()), larger(talk.align(), act.align())) {
        Ok(room) => room,
        Err(_) => panic!("no memory is as large"),
    }
};

/// It is inline so that the wait is made where it stays, and not on the stack.
#[inline(always)]
fn begin<'t, F: Future + 't>(place: &'t mut Block<'_>, make: impl FnOnce() -> F) -> Begun<'t, F::Output> {
    const { assert!(size_of::<F>() <= ROOM.size() && align_of::<F>() <= ROOM.align(), "it has no room") };
    let wait = place.start().cast::<F>();
    // SAFETY: the place is wide enough, and is borrowed for as long as what this gives, so nobody else has it. Whoever gets
    // that waits for it in a future of its own, which is pinned, so it is dropped before what it borrows.
    unsafe {
        wait.write(make());
        Begun::new(wait)
    }
}
