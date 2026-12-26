// SPDX-License-Identifier: GPL-3.0-only

use core::cell::RefCell;
use core::future::poll_fn;
use core::mem;
use core::task::Poll;

use crate::WakerSlot;

/// Numbers that nobody can guess, from the noise of the chip. They are for keys and codes. What needs many of them and
/// no secret, such as a game or a script, takes one from here and makes its own from that.
pub trait Random {
    /// Fills all of it, or changes nothing. It never waits.
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoneLeft>;
}

/// There are not so many now. More come by themselves, unless something is wrong with the chip. Whoever wanted to make a
/// key makes none and says so.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoneLeft;

/// What was drawn ahead, so that nobody has to wait for the chip. Whoever has the chip keeps it full.
pub struct Pool {
    kept: RefCell<Kept>,
    filler: WakerSlot,
}

struct Kept {
    bytes: [u8; Pool::ROOM],
    count: usize,
}

impl Default for Pool {
    fn default() -> Self {
        Self::new()
    }
}

impl Pool {
    /// The most that [`Random::fill`] gives at once.
    pub const ROOM: usize = 128;

    pub const fn new() -> Self {
        Self { kept: RefCell::new(Kept { bytes: [0; Self::ROOM], count: 0 }), filler: WakerSlot::new() }
    }

    /// Ends when it is not full, with how many bytes it has room for.
    pub async fn wants(&self) -> usize {
        poll_fn(|cx| {
            self.filler.register(cx.waker());
            match Self::ROOM - self.kept.borrow().count {
                0 => Poll::Pending,
                room => Poll::Ready(room),
            }
        })
        .await
    }

    /// Takes as many as it has room for.
    pub fn add(&self, fresh: &[u8]) {
        let mut kept = self.kept.borrow_mut();
        let Kept { bytes, count } = &mut *kept;
        for (place, byte) in bytes[*count..].iter_mut().zip(fresh) {
            *place = *byte;
            *count += 1;
        }
    }
}

impl Random for Pool {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoneLeft> {
        let mut kept = self.kept.borrow_mut();
        let left = kept.count.checked_sub(bytes.len()).ok_or(NoneLeft)?;
        let end = mem::replace(&mut kept.count, left);
        let given = &mut kept.bytes[left..end];
        bytes.copy_from_slice(given);
        // Nobody finds here what somebody else has as a key.
        given.fill(0);
        drop(kept);
        self.filler.wake();
        Ok(())
    }
}
