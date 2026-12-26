// SPDX-License-Identifier: GPL-3.0-only

use core::{
    fmt,
    future::Future,
    pin::pin,
    task::{Context, Poll},
};

use oxiflipper_ports::log::{LONGEST, Level, Log, Read, Reader};

use crate::log;

pub struct Kept;

impl Log for Kept {
    fn say(&self, level: Level, tag: &str, text: fmt::Arguments<'_>) {
        log::push(level, tag, text);
    }

    fn reader(&self) -> Reader {
        log::reader()
    }

    fn read<'l>(&self, reader: &mut Reader, room: &'l mut [u8; LONGEST]) -> Option<Read<'l>> {
        log::read(reader, room)
    }

    fn poll_more(&self, cx: &mut Context<'_>, reader: &Reader) -> Poll<()> {
        // It keeps nothing from one look to the next, so a new one each time waits as well.
        pin!(log::more(reader)).poll(cx)
    }
}
