// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::Outside;

/// A few bytes that have to be kept until they mean something.
pub(crate) struct Buffer<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: usize,
    is_cut: bool,
    /// It is whole and was looked at, so the next byte begins a new one.
    is_over: bool,
}

impl<const ROOM: usize> Buffer<ROOM> {
    pub(crate) const fn new() -> Self {
        Self { bytes: [0; ROOM], length: 0, is_cut: false, is_over: false }
    }

    /// The bytes are gone too, and not only forgotten: a password may have been among them.
    pub(crate) fn wipe(&mut self) {
        *self = Self::new();
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    pub(crate) fn outside(&self) -> Outside<'_> {
        Outside { bytes: self.bytes(), is_cut: self.is_cut }
    }

    /// Something is in it, and it is not over.
    pub(crate) fn is_open(&self) -> bool {
        (self.length > 0 || self.is_cut) && !self.is_over
    }

    pub(crate) fn is_cut(&self) -> bool {
        self.is_cut
    }

    pub(crate) fn mark_cut(&mut self) {
        self.push(&[]);
        self.is_cut = true;
    }

    pub(crate) fn close(&mut self) {
        self.is_over = true;
    }

    /// Once something did not fit, nothing after it goes in, so what is there is always the beginning.
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        if self.is_over {
            self.length = 0;
            self.is_cut = false;
            self.is_over = false;
        }
        match self.bytes.get_mut(self.length..self.length + bytes.len()) {
            Some(room) if !self.is_cut => {
                room.copy_from_slice(bytes);
                self.length += bytes.len();
            }
            _ => self.is_cut = true,
        }
    }

    pub(crate) fn drop_last(&mut self, count: usize) {
        self.length = self.length.saturating_sub(count);
    }

    /// Writes over the beginning of what is there, and leaves out this many bytes before it.
    pub(crate) fn begin_with(&mut self, dropped: usize, bytes: &[u8]) {
        self.bytes.copy_within(dropped.min(self.length)..self.length, 0);
        self.length = self.length.saturating_sub(dropped);
        if let Some(place) = self.bytes[..self.length].get_mut(..bytes.len()) {
            place.copy_from_slice(bytes);
        }
    }
}

/// Fails when it does not fit.
impl<const ROOM: usize> fmt::Write for Buffer<ROOM> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text.as_bytes());
        if self.is_cut { Err(fmt::Error) } else { Ok(()) }
    }
}
