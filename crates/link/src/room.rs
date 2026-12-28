// SPDX-License-Identifier: GPL-3.0-only

use core::mem::MaybeUninit;

use oxiflipper_protocol::Inbox;

use crate::{
    Link,
    history::{self, Entry},
    jobs::{self, Job},
    news::News,
    pairings::{MOST_PAIRINGS, Pairing},
    session::Session,
    stops::{self, Stop},
};

/// The memory of a [`Link`], which is too large for a stack. [`Link::new`] makes each part of it in its place.
///
/// Every field is [`MaybeUninit`], and stays so: that is why a new one costs neither flash nor time, and why the firmware
/// may take any block of memory with the size and the alignment of this for one.
pub struct Room<const SESSIONS: usize> {
    pub(crate) inboxes: [MaybeUninit<Inbox>; SESSIONS],
    pub(crate) sessions: [MaybeUninit<Session>; SESSIONS],
    pub(crate) pairings: MaybeUninit<[Option<Pairing>; MOST_PAIRINGS]>,
    pub(crate) stops: [MaybeUninit<Option<Stop>>; stops::PLACES],
    pub(crate) jobs: [MaybeUninit<Option<Job>>; jobs::MOST],
    pub(crate) history: [MaybeUninit<Option<Entry>>; history::MOST],
    pub(crate) news: MaybeUninit<News>,
}

/// The rest of a link is given back by value. What is large belongs in the room: on the device this is less than 1 KB.
const _: () = assert!(size_of::<Link<'_, 2>>() < 256 * size_of::<usize>());

impl<const SESSIONS: usize> Room<SESSIONS> {
    pub const fn new() -> Self {
        Self {
            inboxes: [const { MaybeUninit::uninit() }; SESSIONS],
            sessions: [const { MaybeUninit::uninit() }; SESSIONS],
            pairings: MaybeUninit::uninit(),
            stops: [const { MaybeUninit::uninit() }; stops::PLACES],
            jobs: [const { MaybeUninit::uninit() }; jobs::MOST],
            history: [const { MaybeUninit::uninit() }; history::MOST],
            news: MaybeUninit::uninit(),
        }
    }
}

impl<const SESSIONS: usize> Default for Room<SESSIONS> {
    fn default() -> Self {
        Self::new()
    }
}

/// Makes each of these in its place.
pub(crate) fn fill<T, const COUNT: usize>(
    places: &mut [MaybeUninit<T>; COUNT],
    make: impl Fn() -> T,
) -> [&mut T; COUNT] {
    places.each_mut().map(|place| place.write(make()))
}
