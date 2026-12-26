// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    ops::Range,
    pin::Pin,
    sync::atomic::{
        Ordering::{Relaxed, SeqCst},
        fence,
    },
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
use crate::{held::keep_still, interrupts::Interrupts};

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
pub(super) async fn play<S: Source>(
    feed: Feed<'_>,
    mut plan: impl Plan,
    source: &mut S,
    connect: impl FnOnce(),
) -> Result<(), Stopped<S::Error>> {
    let _still = keep_still();
    let Feed { dma, request, to } = feed;
    let mut channels = [Channel::new(dma.first, Interrupts), Channel::new(dma.second, Interrupts)];
    let mut player = Player::new(&mut channels, request, to, &mut plan);
    let mut connect = Some(connect);
    loop {
        match player.write() {
            Need::Pulses if connect.is_some() => {
                let filled = source.fill(&mut player.pulses).await;
                player.came(filled.map_err(Stopped::Source)?);
            }
            Need::Pulses => {
                let Player { pulses, ring, queue, .. } = &mut player;
                match select(source.fill(pulses), ring.runs_dry(queue)).await {
                    Either::First(filled) => player.came(filled.map_err(Stopped::Source)?),
                    Either::Second(()) => return Err(Stopped::Late),
                }
            }
            need => {
                if let Some(connect) = connect.take() {
                    player.prepare();
                    connect();
                    player.start();
                }
                match need {
                    Need::Time => player.ring.half().await,
                    Need::Nothing => {
                        player.last().await;
                        return Ok(());
                    }
                    Need::Pulses | Need::Late => return Err(Stopped::Late),
                }
            }
        }
    }
}

/// What a player waits for.
enum Need {
    /// More of the signal.
    Pulses,
    /// Room in the ring.
    Time,
    /// The end: it has all of the signal.
    Nothing,
    /// It is too late for anything.
    Late,
}

/// All of it that is the same for every source, so that it is in flash once.
struct Player<'a> {
    ring: Ring<'a>,
    /// It is dropped after the transfers.
    quiet: Quiet,
    plan: &'a mut dyn Plan,
    queue: Queue,
    pulses: [Pulse; 16],
    waiting: Range<usize>,
    is_over: bool,
}

impl<'a> Player<'a> {
    fn new(channels: &'a mut [Channel<'_>; 2], request: Request, to: Registers, plan: &'a mut dyn Plan) -> Self {
        let Registers { timer, time, pin } = to;
        for place in 0..LENGTH {
            put((place, place), plan.rest());
        }
        let [times, pins] = channels;
        let mut quiet = TransferOptions::default();
        quiet.circular = true;
        quiet.complete_transfer_ir = false;
        let mut waking = quiet;
        waking.priority = Priority::High;
        waking.half_transfer_ir = true;
        waking.complete_transfer_ir = true;
        // SAFETY: the rings are never freed, and nobody else has the channels that they belong to. The registers are of a
        // timer that the caller has.
        let ring = unsafe {
            Ring {
                times: times.write_raw(request, RINGS[0].as_slice() as *const _ as *const [u32], time.as_ptr(), quiet),
                pins: pins.write_raw(request, RINGS[1].as_slice() as *const _ as *const [u32], pin.as_ptr(), waking),
            }
        };
        Self {
            ring,
            quiet: Quiet { timer, pin, rest: plan.rest() },
            queue: Queue::new(LENGTH as u32, plan.ahead()),
            plan,
            pulses: [Pulse::low(0); 16],
            waiting: 0..0,
            is_over: false,
        }
    }

    /// So many pulses are there now, and none is the end.
    fn came(&mut self, count: usize) {
        self.waiting = 0..count;
        if count == 0 {
            self.plan.end();
            self.is_over = true;
        }
    }

    /// Writes as much as there is, and as fits.
    fn write(&mut self) -> Need {
        self.queue.follow(self.ring.to_go());
        if !self.is_over && self.queue.progress() != Progress::Playing {
            return Need::Late;
        }
        let room = self.queue.room();
        // Everything goes behind the entry at rest, and the one that takes its place goes last. So the timer sees all of
        // it or nothing.
        let mut first = None;
        let mut count = 0;
        while count < room {
            if let Some(entry) = self.plan.next() {
                match first {
                    None => first = Some(entry),
                    Some(_) => put(self.queue.place(count), entry),
                }
                count += 1;
            } else if let Some(pulse) = self.waiting.next() {
                self.plan.feed(self.pulses[pulse]);
            } else {
                break;
            }
        }
        if let Some(first) = first {
            put(self.queue.place(count), self.plan.rest());
            fence(SeqCst);
            put(self.queue.place(0), first);
            fence(SeqCst);
            self.queue.follow(self.ring.to_go());
            if self.queue.progress() != Progress::Playing {
                return Need::Late;
            }
            self.queue.wrote(count);
        }
        match (count == room, self.is_over) {
            (true, _) => Need::Time,
            (false, false) => Need::Pulses,
            (false, true) => Need::Nothing,
        }
    }

    /// Gives the timer the first entry. A field runs all the time, and stands still from here to the start, for a few beats
    /// in the part of a wave that is off.
    fn prepare(&mut self) {
        let timer = self.quiet.timer;
        timer.cr1().modify(|w| w.set_cen(false));
        timer.dier().modify(|w| w.set_ude(true));
        self.ring.step(timer);
    }

    fn start(&mut self) {
        let timer = self.quiet.timer;
        for _ in 0..self.plan.ahead() {
            self.ring.step(timer);
        }
        timer.cr1().modify(|w| w.set_cen(true));
    }

    /// Comes back when the last pulse is over.
    async fn last(&mut self) {
        while self.queue.progress() != Progress::Over {
            Timer::after_millis(1).await;
            self.queue.follow(self.ring.to_go());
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
