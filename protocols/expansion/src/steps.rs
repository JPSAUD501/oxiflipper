// SPDX-License-Identifier: GPL-3.0-only

/// Two steps come of one frame, and two of an end, and the 5 V can go back at the same moment.
const ROOM: usize = 5;

/// What is to be done, in order. No byte is heard while something waits here, so it stays short.
pub(crate) struct Steps<T>([Option<T>; ROOM]);

impl<T: Copy> Steps<T> {
    pub(crate) const fn new() -> Self {
        Self([None; ROOM])
    }

    pub(crate) fn push(&mut self, step: T) {
        let free = self.0.iter_mut().find(|place| place.is_none());
        debug_assert!(free.is_some(), "more steps than a frame and an end have");
        if let Some(place) = free {
            *place = Some(step);
        }
    }

    pub(crate) fn pop(&mut self) -> Option<T> {
        let step = self.0[0].take();
        self.0.rotate_left(1);
        step
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0[0].is_none()
    }
}
