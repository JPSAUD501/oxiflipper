// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    task::{Context, Poll},
};

use embassy_sync::waitqueue::WakerRegistration;
use embassy_time::Instant;

use crate::{End, Gone, Wires};

/// What moves in one packet of an endpoint, at most.
pub(crate) const PACKET: usize = 64;

/// How the computer is, at a glance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Computer {
    /// It has not set the device up.
    Nobody,
    Here,
    Asleep,
}

/// Whether the computer is there, and what moves while it is. The cable itself only the charger sees: here, one that is
/// out looks like a computer that sleeps.
///
/// Everybody who waits for something here is in one task.
pub struct Line<'d> {
    pub(crate) wires: &'d dyn Wires,
    is_set_up: Cell<bool>,
    /// How many times a computer did that.
    visit: Cell<u32>,
    is_asleep: Cell<bool>,
    /// The computer lets the device wake it.
    may_wake: Cell<bool>,
    has_to_wake: Cell<bool>,
    /// Since when the computer has not asked what the device is.
    starts_over: Cell<Option<Instant>>,
    bell: RefCell<WakerRegistration>,
}

impl<'d> Line<'d> {
    pub(crate) const fn new(wires: &'d dyn Wires) -> Self {
        Self {
            wires,
            is_set_up: Cell::new(false),
            visit: Cell::new(0),
            is_asleep: Cell::new(false),
            may_wake: Cell::new(false),
            has_to_wake: Cell::new(false),
            starts_over: Cell::new(None),
            bell: RefCell::new(WakerRegistration::new()),
        }
    }

    /// The computer set the device up, and is awake.
    pub fn is_here(&self) -> bool {
        self.computer() == Computer::Here
    }

    pub const fn computer(&self) -> Computer {
        match (self.is_set_up.get(), self.is_asleep.get()) {
            (false, _) => Computer::Nobody,
            (true, false) => Computer::Here,
            (true, true) => Computer::Asleep,
        }
    }

    /// The same, and whoever asks is woken when it may be another way, or said something.
    pub fn watch(&self, cx: &mut Context<'_>) -> Computer {
        self.hears_news(cx);
        self.computer()
    }

    /// Which time it is that a computer set the device up. What was for the time before is for nobody any more.
    pub(crate) const fn visit(&self) -> u32 {
        self.visit.get()
    }

    pub async fn here(&self) {
        self.until(|| self.is_here().then_some(())).await;
    }

    pub async fn gone(&self) {
        self.until(|| (!self.is_here()).then_some(())).await;
    }

    /// Wakes a computer that sleeps, if it allows that. After an `Ok` it was asked to, and may take its time.
    pub(crate) async fn wake(&self) -> Result<(), Gone> {
        if self.is_here() {
            return Ok(());
        }
        if !self.asks_to_wake() {
            return Err(Gone);
        }
        self.until(|| (!self.has_to_wake.get()).then_some(())).await;
        if self.is_asleep.get() { Err(Gone) } else { Ok(()) }
    }

    /// Whether the computer allows it, and then it happens.
    pub fn asks_to_wake(&self) -> bool {
        let may_it = self.is_set_up.get() && self.may_wake.get();
        if may_it && !self.has_to_wake.replace(true) {
            self.ring();
        }
        may_it
    }

    /// Waits until this gives something. It is asked again after each thing that the computer does.
    pub(crate) async fn until<R>(&self, mut look: impl FnMut() -> Option<R>) -> R {
        poll_fn(|cx| match look() {
            Some(found) => Poll::Ready(found),
            None => {
                self.hears_news(cx);
                Poll::Pending
            }
        })
        .await
    }

    /// Otherwise whoever waits hears when it is there no more.
    fn is_still_here(&self, cx: &mut Context<'_>) -> Result<(), Gone> {
        self.hears_news(cx);
        if self.is_here() { Ok(()) } else { Err(Gone) }
    }

    /// From now on it wakes this one.
    pub(crate) fn hears_news(&self, cx: &mut Context<'_>) {
        self.bell.borrow_mut().register(cx.waker());
    }

    /// The next packet, and how long it was. Dropped before it ends, it leaves the packet for the next.
    pub(crate) async fn read(&self, end: End, room: &mut [u8]) -> Result<usize, Gone> {
        poll_fn(|cx| self.poll_read(cx, end, room)).await
    }

    pub(crate) fn poll_read(&self, cx: &mut Context<'_>, end: End, room: &mut [u8]) -> Poll<Result<usize, Gone>> {
        self.is_still_here(cx)?;
        self.wires.poll_read(cx, end, room)
    }

    /// Ends when the last packet has a place in the hardware. None of them is empty, unless there is nothing to write.
    pub(crate) async fn write(&self, end: End, bytes: &[u8]) -> Result<(), Gone> {
        let mut rest = bytes;
        poll_fn(|cx| {
            loop {
                let (packet, after) = rest.split_at(rest.len().min(PACKET));
                match self.poll_write(cx, end, packet) {
                    Poll::Ready(Ok(())) if !after.is_empty() => rest = after,
                    other => return other,
                }
            }
        })
        .await
    }

    /// At most one packet.
    pub(crate) fn poll_write(&self, cx: &mut Context<'_>, end: End, packet: &[u8]) -> Poll<Result<(), Gone>> {
        self.is_still_here(cx)?;
        self.wires.poll_write(cx, end, packet)
    }

    /// Ends when the computer has taken all that was written. When nobody listens it may never end.
    pub(crate) async fn settle(&self, end: End) -> Result<(), Gone> {
        poll_fn(|cx| self.poll_settle(cx, end)).await
    }

    pub(crate) fn poll_settle(&self, cx: &mut Context<'_>, end: End) -> Poll<Result<(), Gone>> {
        self.is_still_here(cx)?;
        self.wires.poll_taken(cx, end)
    }

    pub(crate) fn ring(&self) {
        self.bell.borrow_mut().wake();
    }
}

/// The side of the device.
impl Line<'_> {
    pub(crate) fn starts_over(&self, since: Option<Instant>) {
        self.starts_over.set(since);
        self.is_set_up.set(false);
        self.is_asleep.set(false);
        self.may_wake.set(false);
        self.has_to_wake.set(false);
        self.ring();
    }

    pub(crate) fn since_start(&self) -> Option<Instant> {
        self.starts_over.get()
    }

    pub(crate) fn was_asked(&self) {
        self.starts_over.set(None);
    }

    pub(crate) fn set_up(&self, is_set_up: bool) {
        if is_set_up {
            self.visit.set(self.visit.get().wrapping_add(1));
        }
        self.is_set_up.set(is_set_up);
        self.ring();
    }

    pub(crate) const fn is_set_up(&self) -> bool {
        self.is_set_up.get()
    }

    pub(crate) fn sleeps(&self, is_asleep: bool) {
        self.is_asleep.set(is_asleep);
        // One that sleeps asks nothing.
        self.starts_over.set(None);
        self.has_to_wake.set(false);
        self.ring();
    }

    pub(crate) fn allows_waking(&self, may_wake: bool) {
        self.may_wake.set(may_wake);
    }

    pub(crate) const fn may_wake(&self) -> bool {
        self.may_wake.get()
    }

    pub(crate) fn wants_to_wake(&self, cx: &mut Context<'_>) -> bool {
        self.hears_news(cx);
        self.has_to_wake.get()
    }
}
