// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::{pending, poll_fn},
    task::Poll,
};

use embassy_futures::{
    join::join,
    poll_once,
    select::{Either4, select4},
};
use embassy_time::{Duration, Timer};
use oxiflipper_usb::{Driver, Gone, Reader, Signals};

use crate::{Own, Speaks, Tally};

/// This many bytes leave without a pause between them, when they come together. A message of Modbus has no more.
pub const MOST: usize = 256;
/// What the computer sends at once.
const PACKET: usize = 64;
/// How many of them the hardware keeps until somebody reads.
const KEPT: usize = 2;
/// How long to wait for the next packet after a whole one, because a message that is longer than one has more. A computer
/// sends several in each millisecond.
const FOLLOWS: Duration = Duration::from_millis(2);

pub(crate) struct ToPin<'t> {
    tally: &'t Tally,
    /// One is on its way out, while the other gets what comes meanwhile.
    batches: [Batch; 2],
}

struct Batch {
    /// With a place for what the hardware still has when the computer wants another line.
    bytes: [u8; MOST + KEPT * PACKET],
    count: usize,
    /// The last packet was a whole one.
    is_cut: bool,
    /// The device says this itself, so nothing of the computer goes along.
    is_own: bool,
}

impl<'t> ToPin<'t> {
    pub const fn new(tally: &'t Tally) -> Self {
        Self { tally, batches: [Batch::new(), Batch::new()] }
    }

    /// Ends once the computer `changed` the line, when all that it had said before that is on the wire.
    pub async fn pass<'d, D: Driver<'d>>(
        &mut self,
        reader: &mut Reader<'d, D>,
        speaks: &mut impl Speaks,
        signals: &Signals<'d>,
        own: &Own,
        changed: impl AsyncFn(),
    ) {
        let tally = self.tally;
        let [now, next] = &mut self.batches;
        let (mut now, mut next) = (now, next);
        loop {
            let is_said = Cell::new(false);
            let say = async {
                now.say(speaks, tally).await;
                is_said.set(true);
            };
            // They are asked in this order, so the second sees at once when the first is done.
            let ((), is_last) = join(say, next.gather(reader, signals, tally, own, &is_said, &changed)).await;
            core::mem::swap(&mut now, &mut next);
            if is_last {
                now.say(speaks, tally).await;
                return;
            }
        }
    }
}

impl Batch {
    const fn new() -> Self {
        Self { bytes: [0; _], count: 0, is_cut: false, is_own: false }
    }

    async fn say(&mut self, speaks: &mut impl Speaks, tally: &Tally) {
        if self.count > 0 {
            speaks.say(self.bytes.get(..self.count).unwrap_or(&self.bytes)).await;
            tally.reached_pin(self.count as u32);
            (self.count, self.is_own) = (0, false);
        }
    }

    /// Ends when what is here has to leave and what was before it `is_said`. It gives true when the computer wants another
    /// line, and then all that is here is from before that.
    async fn gather<'d, D: Driver<'d>>(
        &mut self,
        reader: &mut Reader<'d, D>,
        signals: &Signals<'d>,
        tally: &Tally,
        own: &Own,
        is_said: &Cell<bool>,
        changed: &impl AsyncFn(),
    ) -> bool {
        loop {
            let (is_empty, is_full) = (self.count == 0, self.is_own || self.count > MOST - PACKET);
            let mut said = [0; Own::MOST];
            let is_cut = self.is_cut && !is_full;
            let goes = async {
                if is_empty {
                    pending::<()>().await;
                }
                if is_cut {
                    Timer::after(FOLLOWS).await;
                }
                poll_fn(|_| if is_said.get() { Poll::Ready(()) } else { Poll::Pending }).await;
            };
            let more = async {
                if is_full {
                    pending::<()>().await;
                }
                self.read(reader, signals).await
            };
            let own = async {
                if !is_empty {
                    pending::<()>().await;
                }
                own.next(&mut said).await
            };
            match select4(changed(), more, own, goes).await {
                Either4::First(()) => {
                    for _ in 0..KEPT {
                        if let Poll::Ready(count) = poll_once(self.read(reader, signals)) {
                            self.took(count, tally);
                        }
                    }
                    return true;
                }
                Either4::Second(count) => self.took(count, tally),
                Either4::Third(count) => {
                    self.bytes[..said.len()].copy_from_slice(&said);
                    (self.count, self.is_cut, self.is_own) = (count, false, true);
                }
                Either4::Fourth(()) => return false,
            }
        }
    }

    async fn read<'d, D: Driver<'d>>(&mut self, reader: &mut Reader<'d, D>, signals: &Signals<'d>) -> usize {
        let Some(room) = self.bytes.get_mut(self.count..).and_then(<[u8]>::first_chunk_mut) else {
            return pending().await;
        };
        loop {
            match reader.read(room).await {
                Ok(count) => return count,
                Err(Gone) => signals.here().await,
            }
        }
    }

    fn took(&mut self, count: usize, tally: &Tally) {
        self.count += count;
        self.is_cut = count == PACKET;
        tally.computer_spoke();
    }
}

impl Drop for ToPin<'_> {
    /// Some of what was on its way may be on the wire. Nobody knows how much, so all of it counts.
    fn drop(&mut self) {
        let left: usize = self.batches.iter().map(|batch| batch.count).sum();
        self.tally.lost_to_pin(left as u32);
    }
}
