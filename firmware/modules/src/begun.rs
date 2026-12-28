// SPDX-License-Identifier: GPL-3.0-only

#![allow(unsafe_code)]

use core::future::Future;
use core::pin::Pin;
use core::ptr::NonNull;
use core::task::{Context, Poll};

/// Something that goes on in a place that is not its own. What it had is given back when this is dropped.
pub struct Begun<'j, T>(NonNull<dyn Future<Output = T> + 'j>);

impl<'j, T> Begun<'j, T> {
    /// # Safety
    /// Nothing else leads to it, and it stays where it is until this is dropped, which drops it too.
    pub unsafe fn new(doing: NonNull<dyn Future<Output = T> + 'j>) -> Self {
        Self(doing)
    }
}

impl<T> Future for Begun<'_, T> {
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<T> {
        // SAFETY: as whoever made this promised.
        unsafe { Pin::new_unchecked(self.0.as_mut()) }.poll(context)
    }
}

impl<T> Drop for Begun<'_, T> {
    fn drop(&mut self) {
        // SAFETY: the same, and this is the only time that it is dropped.
        unsafe { self.0.drop_in_place() };
    }
}
