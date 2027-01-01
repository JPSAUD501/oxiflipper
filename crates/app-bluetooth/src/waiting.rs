// SPDX-License-Identifier: GPL-3.0-only

use core::mem::discriminant;

use oxiflipper_hid::Report;
use oxiflipper_second_core::{Head, Layout};

/// What was pressed and is not on its way yet.
pub struct Reports {
    waiting: [Option<Report>; Self::MOST + 2],
    count: usize,
}

/// The values of characteristics that wait, each with its [`Head`].
pub struct Values {
    bytes: [u8; Self::ROOM],
    length: usize,
}

impl Reports {
    /// From then on the last one of its kind is replaced, so what a key does last always gets there. There are three
    /// kinds, so the other two always have a place.
    const MOST: usize = 16;

    pub const fn new() -> Self {
        Self { waiting: [None; Self::MOST + 2], count: 0 }
    }

    pub fn push(&mut self, report: Report) {
        let is_same = |other: &Option<Report>| other.is_some_and(|other| discriminant(&other) == discriminant(&report));
        let last = self.waiting.iter().rposition(is_same).filter(|_| self.count >= Self::MOST);
        let at = last.unwrap_or(self.count);
        if let Some(room) = self.waiting.get_mut(at) {
            *room = Some(report);
            self.count = self.count.max(at + 1);
        }
    }

    pub const fn first(&self) -> Option<Report> {
        self.waiting[0]
    }

    pub fn drop_first(&mut self) {
        self.waiting.copy_within(1.., 0);
        self.waiting[Self::MOST + 1] = None;
        self.count = self.count.saturating_sub(1);
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

impl Values {
    /// The longest one, and some short ones beside it.
    const ROOM: usize = 1024;

    pub const fn new() -> Self {
        Self { bytes: [0; Self::ROOM], length: 0 }
    }

    /// False when there is no room.
    pub fn push(&mut self, channel: u8, value: &[u8]) -> bool {
        let start = self.length + Head::LENGTH;
        let end = start + value.len();
        let Some(room) = self.bytes.get_mut(self.length..end) else { return false };
        let (head, body) = room.split_at_mut(Head::LENGTH);
        head.copy_from_slice(&Head { channel, length: value.len() as u16, starts: true, goes_on: false }.bytes());
        body.copy_from_slice(value);
        self.length = end;
        true
    }

    pub fn first(&self) -> Option<(u8, &[u8])> {
        let (head, rest) = self.bytes.get(..self.length)?.split_first_chunk()?;
        let Head { channel, length, .. } = Head::read(*head);
        Some((channel, rest.get(..length.into())?))
    }

    pub fn drop_first(&mut self) {
        let Some((_, value)) = self.first() else { return };
        let end = Head::LENGTH + value.len();
        self.bytes.copy_within(end..self.length, 0);
        self.length -= end;
    }

    pub const fn clear(&mut self) {
        self.length = 0;
    }
}

const _: () = assert!(Values::ROOM > Head::LENGTH + Layout::LONGEST_VALUE);
