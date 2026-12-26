// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::poll_fn,
    ops::Deref,
    task::{Context, Poll},
};

use embassy_sync::waitqueue::WakerRegistration;
use oxiflipper_kit::{Ban, By, Ending, Nature, News, Part, Refusal, Right, Session};

use crate::{
    Allowed,
    place::{Closes, Opened, Place},
    ring::Ring,
};

/// For what waits in each direction. The longest messages go through in pieces.
const ROOM: usize = 512;

/// Between an app that carries the remote control over a wire or a radio of its own and the link of the device. The link
/// asks the person about whoever comes this way, each time.
pub struct SessionDesk {
    table: RefCell<Table>,
}

struct Table {
    /// From the program.
    came: Ring<u8, ROOM>,
    /// For the program.
    said: Ring<u8, ROOM>,
    /// The app heard that there was no room for all.
    is_short: bool,
    /// The app took all that there was, and has to hear when there is more.
    is_waiting: bool,
    ended: Option<Ending>,
    is_closed: bool,
    app: WakerRegistration,
    reader: WakerRegistration,
    writer: WakerRegistration,
}

impl Default for SessionDesk {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionDesk {
    pub const fn new() -> Self {
        let table = Table {
            came: Ring::new(0),
            said: Ring::new(0),
            is_short: false,
            is_waiting: true,
            ended: None,
            is_closed: false,
            app: WakerRegistration::new(),
            reader: WakerRegistration::new(),
            writer: WakerRegistration::new(),
        };
        Self { table: RefCell::new(table) }
    }

    /// What came from the program, at least a byte. 0 is that the app ended it.
    pub async fn read(&self, into: &mut [u8]) -> usize {
        poll_fn(|cx| {
            let table = &mut *self.table.borrow_mut();
            table.reader.register(cx.waker());
            if table.is_closed {
                return Poll::Ready(0);
            }
            let count = table.came.take(into);
            if table.is_short {
                table.app.wake();
            }
            if count == 0 { Poll::Pending } else { Poll::Ready(count) }
        })
        .await
    }

    /// Gives this to the program, as far as there is room for it, which is at least a byte. 0 is that the app ended it.
    pub async fn write(&self, bytes: &[u8]) -> usize {
        poll_fn(|cx| {
            let table = &mut *self.table.borrow_mut();
            table.writer.register(cx.waker());
            if table.is_closed {
                return Poll::Ready(0);
            }
            let count = table.said.put(bytes);
            table.app.wake();
            if count == 0 { Poll::Pending } else { Poll::Ready(count) }
        })
        .await
    }

    /// The link is done with this session. When that is [`Ending::Whole`], the app hears of it after it took all that is
    /// left for the program.
    pub fn end(&self, how: Ending) {
        let table = &mut *self.table.borrow_mut();
        table.ended.get_or_insert(how);
        table.app.wake();
    }
}

impl Closes for SessionDesk {
    fn close(&self) {
        let table = &mut *self.table.borrow_mut();
        table.is_closed = true;
        table.reader.wake();
        table.writer.wake();
    }
}

/// The [`Session`] of the app that is open.
pub struct AppSession<'p, D: Deref<Target = SessionDesk> + Clone, M> {
    place: &'p Place<D>,
    make: M,
    allowed: Allowed,
    opened: Option<Opened<'p, D>>,
    ended: Option<Ending>,
}

impl<'p, D: Deref<Target = SessionDesk> + Clone, M: Fn() -> Option<D>> AppSession<'p, D, M> {
    /// `make` gives a new desk, or none when there is no memory for it.
    pub const fn new(place: &'p Place<D>, make: M, allowed: Allowed) -> Self {
        Self { place, make, allowed, opened: None, ended: None }
    }

    /// Before the app hears of anything: whether that is a key whose action `sends` on the picture.
    pub const fn set_key(&mut self, sends: bool) {
        self.allowed.set_key(sends);
    }

    pub fn set_locked(&mut self, is_locked: bool) {
        if is_locked && self.opened.take().is_some() {
            self.ended = Some(Ending::Stopped);
        }
        self.allowed.set_locked(is_locked);
    }

    /// [`Hardware::stop`](oxiflipper_kit::Hardware::stop) for [`Part::Session`]. No news comes of it.
    pub fn stop(&mut self) {
        (self.opened, self.ended) = (None, None);
    }

    /// What the app hears next.
    pub fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<News<'static>> {
        if let Some(desk) = &self.opened {
            let table = &mut *desk.table.borrow_mut();
            table.app.register(cx.waker());
            if table.is_waiting && !table.said.is_empty() {
                table.is_waiting = false;
                return Poll::Ready(News::Waiting);
            }
            if table.is_short && table.ended.is_none() && table.came.room() >= ROOM / 2 {
                table.is_short = false;
                return Poll::Ready(News::Room(Part::Session, 0));
            }
            self.ended = table.ended.filter(|how| *how != Ending::Whole || table.said.is_empty());
        }
        let Some(how) = self.ended.take() else { return Poll::Pending };
        self.opened = None;
        Poll::Ready(News::Ended(Part::Session, how))
    }

    fn desk(&self) -> Result<&SessionDesk, Refusal> {
        self.opened.as_deref().ok_or(Refusal::NotAllowed(Ban::Key))
    }
}

impl<D: Deref<Target = SessionDesk> + Clone, M: Fn() -> Option<D>> Session for AppSession<'_, D, M> {
    fn open(&mut self) -> Result<(), Refusal> {
        self.allowed.check(Right::Remote, Nature::Serves)?;
        self.stop();
        self.opened = Some(Opened::new(self.place, &self.make).ok_or(Refusal::InUse(By::Other))?);
        Ok(())
    }

    fn feed(&mut self, bytes: &[u8]) -> Result<usize, Refusal> {
        let table = &mut *self.desk()?.table.borrow_mut();
        if table.ended.is_some() {
            // The app hears of that next.
            return Ok(bytes.len());
        }
        let count = table.came.put(bytes);
        table.is_short = count < bytes.len();
        table.reader.wake();
        Ok(count)
    }

    fn take(&mut self, into: &mut [u8]) -> Result<usize, Refusal> {
        let table = &mut *self.desk()?.table.borrow_mut();
        let count = table.said.take(into);
        table.is_waiting |= count < into.len();
        table.writer.wake();
        if table.ended.is_some() {
            table.app.wake();
        }
        Ok(count)
    }
}
