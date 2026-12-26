// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;
use core::future::poll_fn;
use core::task::{Context, Poll};

pub use oxiflipper_services::log::{LONGEST, Level, Line, Read, Reader};

/// The last things that happened, for a developer. Any number can read it at once, each with a [`Reader`] of its own.
pub trait Log {
    /// `tag` is who says it. What is less important than the person asked for does not get in.
    fn say(&self, level: Level, tag: &str, text: fmt::Arguments<'_>);

    /// For one that reads from the oldest line on.
    fn reader(&self) -> Reader;

    /// The next line for this reader, in `room`, or nothing while there is no new one.
    fn read<'l>(&self, reader: &mut Reader, room: &'l mut [u8; LONGEST]) -> Option<Read<'l>>;

    /// Ready while there is something to read, and wakes the one who asked when a line comes. Several may wait at once.
    fn poll_more(&self, cx: &mut Context<'_>, reader: &Reader) -> Poll<()>;
}

impl dyn Log + '_ {
    /// Waits until there is something that this one did not read yet.
    pub async fn more(&self, reader: &Reader) {
        poll_fn(|cx| self.poll_more(cx, reader)).await;
    }
}
