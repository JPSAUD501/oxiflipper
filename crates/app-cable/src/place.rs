// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, future::poll_fn, ops::Deref, task::Poll};

use embassy_sync::waitqueue::WakerRegistration;

/// Where what an app opened waits for the part of the device that serves it. There is room for one, and it is empty while
/// no app has anything open.
///
/// `D` is a counted reference to the desk between the two, so that its memory is only taken while there is one.
pub struct Place<D> {
    desk: RefCell<(Option<D>, WakerRegistration)>,
}

/// What stands between an app and who serves it.
pub trait Closes {
    /// The app let go of it.
    fn close(&self);
}

/// What the app has open. It is closed when this is dropped.
pub struct Opened<'p, D: Deref<Target: Closes>> {
    place: &'p Place<D>,
    desk: D,
}

impl<D> Default for Place<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D> Place<D> {
    pub const fn new() -> Self {
        Self { desk: RefCell::new((None, WakerRegistration::new())) }
    }
}

impl<D: Clone> Place<D> {
    pub fn look(&self) -> Option<D> {
        self.desk.borrow().0.clone()
    }

    /// Waits until an app has something open.
    pub async fn next(&self) -> D {
        poll_fn(|cx| {
            let (desk, waker) = &mut *self.desk.borrow_mut();
            waker.register(cx.waker());
            desk.clone().map_or(Poll::Pending, Poll::Ready)
        })
        .await
    }
}

impl<'p, D: Clone + Deref<Target: Closes>> Opened<'p, D> {
    /// None when there is one already, or no memory for it.
    pub fn new(place: &'p Place<D>, make: impl FnOnce() -> Option<D>) -> Option<Self> {
        let (waiting, waker) = &mut *place.desk.borrow_mut();
        if waiting.is_some() {
            return None;
        }
        let desk = make()?;
        *waiting = Some(desk.clone());
        waker.wake();
        Some(Self { place, desk })
    }
}

impl<D: Deref<Target: Closes>> Deref for Opened<'_, D> {
    type Target = D::Target;

    fn deref(&self) -> &D::Target {
        &self.desk
    }
}

impl<D: Deref<Target: Closes>> Drop for Opened<'_, D> {
    fn drop(&mut self) {
        self.desk.close();
        self.place.desk.borrow_mut().0 = None;
    }
}
