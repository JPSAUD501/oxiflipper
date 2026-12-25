// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::Pin,
    sync::atomic::{Ordering::Relaxed, fence},
    task::Poll,
};

use embassy_futures::select::{Either, select};
use embassy_stm32::{
    dma::{Channel, Priority, Request, Transfer, TransferOptions},
    pac::{
        common::{RW, Reg},
        timer::TimBasicNoCr2,
    },
};
use embassy_time::Timer;
use oxiflipper_edges::{Entry, Plan, Progress, Queue};
use oxiflipper_signal::{Pulse, Source};

use super::{Dma, LENGTH, RINGS};
use crate::interrupts::Interrupts;

/// Why a signal ended before its last pulse. The pin is at rest by then.
#[derive(Debug, defmt::Format)]
pub enum Stopped<E> {
    /// There is no next piece of it.
    Source(E),
    /// The next piece came too late, and there is a silence where it should be.
    Late,
}

/// A timer that is ready, and the two of its registers that DMA writes each time it goes around.
#[derive(Clone, Copy)]
pub(super) struct Registers {
    pub timer: TimBasicNoCr2,
    pub time: Reg<u32, RW>,
    pub pin: Reg<u32, RW>,
}

pub(super) struct Feed<'b> {
    pub dma: Dma<'b>,
    /// When that timer goes around.
    pub request: Request,
    pub to: Registers,
}

/// Plays a whole signal, and comes back when its last pulse is over. `connect` gives the pin to the timer, which has the
/// first entry by then.
pub(super) async fn play<S: Source, P: Plan>(
    feed: Feed<'_>,
    mut plan: P,
    source: &mut S,
    connect: impl FnOnce(),
) -> Result<(), Stopped<S::Error>> {
    let Feed { dma, request, to: Registers { timer, time, pin } } = feed;
    for place in 0..LENGTH {
        put((place, place), plan.rest());
    }
    // It is dropped after the transfers.
    let _quiet = Quiet { timer, pin, rest: plan.rest() };
    let mut times = Channel::new(dma.first, Interrupts);
    let mut pins = Channel::new(dma.second, Interrupts);
    let mut quiet = TransferOptions::default();
    quiet.circular = true;
    quiet.complete_transfer_ir = false;
    let mut waking = quiet;
    waking.priority = Priority::High;
    waking.half_transfer_ir = true;
    waking.complete_transfer_ir = true;
    // SAFETY: the rings are never freed, and nobody else has the channels that they belong to. The registers are of a
    // timer that the caller has.
    let mut ring = unsafe {
        Ring {
            times: times.write_raw(request, RINGS[0].as_slice() as *const _ as *const [u32], time.as_ptr(), quiet),
            pins: pins.write_raw(request, RINGS[1].as_slice() as *const _ as *const [u32], pin.as_ptr(), waking),
        }
    };

    let mut queue = Queue::new(LENGTH as u32, P::AHEAD);
    let mut connect = Some(connect);
    let mut pulses = [Pulse::low(0); 16];
    let mut waiting = 0..0;
    let mut is_over = false;
    loop {
        queue.follow(ring.to_go());
        if !is_over && queue.progress() != Progress::Playing {
            return Err(Stopped::Late);
        }
        let room = queue.room();
        // Everything goes behind the entry at rest, and the one that takes its place goes last. So the timer sees all of
        // it or nothing.
        let mut first = None;
        let mut count = 0;
        while count < room {
            if let Some(entry) = plan.next() {
                match first {
                    None => first = Some(entry),
                    Some(_) => put(queue.place(count), entry),
                }
                count += 1;
            } else if let Some(pulse) = waiting.next() {
                plan.feed(pulses[pulse]);
            } else {
                break;
            }
        }
        if let Some(first) = first {
            put(queue.place(count), plan.rest());
            fence(core::sync::atomic::Ordering::SeqCst);
            put(queue.place(0), first);
            fence(core::sync::atomic::Ordering::SeqCst);
            queue.follow(ring.to_go());
            if queue.progress() != Progress::Playing {
                return Err(Stopped::Late);
            }
            queue.wrote(count);
        }

        let is_full = count == room;
        if !is_full && !is_over {
            let filled = match connect {
                Some(_) => source.fill(&mut pulses).await,
                None => match select(source.fill(&mut pulses), ring.runs_dry(&mut queue)).await {
                    Either::First(filled) => filled,
                    Either::Second(()) => return Err(Stopped::Late),
                },
            };
            waiting = 0..filled.map_err(Stopped::Source)?;
            if waiting.is_empty() {
                plan.end();
                is_over = true;
            }
            continue;
        }
        if let Some(connect) = connect.take() {
            // A field runs all the time. It stands still for these few beats, in the part of a wave that is off.
            timer.cr1().modify(|w| w.set_cen(false));
            timer.dier().modify(|w| w.set_ude(true));
            ring.step(timer);
            connect();
            for _ in 0..P::AHEAD {
                ring.step(timer);
            }
            timer.cr1().modify(|w| w.set_cen(true));
        }
        if is_full {
            ring.half().await;
        } else {
            while queue.progress() != Progress::Over {
                Timer::after_millis(1).await;
                queue.follow(ring.to_go());
            }
            return Ok(());
        }
    }
}

fn put((time, pin): (usize, usize), entry: Entry) {
    RINGS[0][time].store(entry.time, Relaxed);
    RINGS[1][pin].store(entry.pin, Relaxed);
}

struct Ring<'a> {
    times: Transfer<'a>,
    pins: Transfer<'a>,
}

impl Ring<'_> {
    /// Both channels answer to the same request, one a few beats after the other.
    fn to_go(&self) -> u32 {
        loop {
            let to_go = self.pins.get_remaining_transfers();
            if self.times.get_remaining_transfers() == to_go {
                return to_go;
            }
        }
    }

    /// Makes the timer go around by hand, which takes the next entry.
    fn step(&self, timer: TimBasicNoCr2) {
        let before = self.to_go();
        timer.egr().write(|w| w.set_ug(true));
        while self.to_go() == before {}
    }

    /// Comes back when DMA gets to the middle of the ring, or to its end.
    async fn half(&mut self) {
        let is_first_half = |ring: &Self| ring.to_go() > LENGTH as u32 / 2;
        let before = is_first_half(self);
        poll_fn(|context| {
            // It never ends. This is how it wakes a task.
            let _ = Pin::new(&mut self.pins).poll(context);
            if is_first_half(self) == before { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
    }

    async fn runs_dry(&self, queue: &mut Queue) {
        while queue.progress() == Progress::Playing {
            Timer::after_millis(5).await;
            queue.follow(self.to_go());
        }
    }
}

/// Leaves the pin at rest when nobody feeds the timer any more.
struct Quiet {
    timer: TimBasicNoCr2,
    pin: Reg<u32, RW>,
    rest: Entry,
}

impl Drop for Quiet {
    fn drop(&mut self) {
        self.timer.dier().modify(|w| w.set_ude(false));
        self.pin.write_value(self.rest.pin);
    }
}
