// SPDX-License-Identifier: GPL-3.0-only

use core::{
    pin::pin,
    task::{Context, Poll, Waker},
};

/// Runs a future to its end, for a program that has the device for itself and nothing else to do. The hardware under it
/// does not wait for anybody either, so it is done when it is asked the first time.
///
/// It is never put into who calls it. That keeps the memory of each future to the time that it runs, which halves what an
/// update needs of it.
#[inline(never)]
pub fn finish<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return value;
        }
    }
}
