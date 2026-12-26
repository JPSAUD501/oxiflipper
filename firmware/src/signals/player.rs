// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    mem,
    pin::Pin,
    sync::atomic::{
        AtomicU32,
        Ordering::{Relaxed, SeqCst},
        fence,
    },
    task::{Context, Poll},
};

use embassy_stm32::{
    dma::{Channel, Priority, Request, Transfer, TransferOptions},
    pac::{
        common::{RW, Reg},
        timer::TimBasicNoCr2,
    },
};
use embassy_time::{Duration, Instant};
use oxiflipper_edges::{Entry, Left, PER_MICRO, Plan, Progress, Queue, low_and_high};
use oxiflipper_ports::{Late, Piece};
use oxiflipper_signal::{Pulse, Source};

use super::{Dma, Rings, wake_after};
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

/// Gives the pin to the timer, which has the first entry by then. It is asked once.
pub(super) trait Connect {
    fn connect(&mut self);
}

impl<F: FnMut()> Connect for F {
    fn connect(&mut self) {
        self();
    }
}

/// Plays a whole signal, and comes back when its last pulse is over.
pub(super) async fn play<S: Source>(
    feed: Feed<'_>,
    plan: impl Plan,
    source: &mut S,
    connect: impl FnMut(),
) -> Result<(), Stopped<S::Error>> {
    Player::new(feed, plan, connect).play(source).await
}

/// Plays what it is given, for as long as more comes in time.
///
/// It begins when whoever has the pulses has to wait for it for the first time. By then it has as much ahead as that one
/// wants to have.
pub(super) struct Player<'b, P, C> {
    /// It is dropped first, which leaves the pin at rest.
    playing: Playing<'b>,
    plan: P,
    pin: C,
}

impl<'b, P: Plan, C: Connect> Player<'b, P, C> {
    /// `connect` gives the pin to the timer, and takes it back when it is dropped.
    pub fn new(feed: Feed<'b>, plan: P, connect: C) -> Self {
        Self { playing: Playing::new(feed, &plan), plan, pin: connect }
    }

    /// Has somebody hear each pulse once it went out. The plan has to be one that [`low_and_high`] knows.
    pub fn aloud(mut self, hear: Option<&'b dyn Fn(Pulse)>) -> Self {
        self.playing.hear = hear;
        self
    }

    /// Takes the pulses that come next, as many as there is room for and at least one, or wakes the task when there is
    /// room.
    pub fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.playing.poll_play(cx, &mut self.plan, &mut self.pin, pulses)
    }

    /// Ready when so many microseconds or fewer are left before more has to be there. With 0 nothing more comes, and it is
    /// ready when the last pulse is over.
    pub fn poll_left(&mut self, cx: &mut Context<'_>, micros: u32) -> Poll<Result<(), Late>> {
        self.playing.poll_left(cx, &mut self.plan, &mut self.pin, micros)
    }

    /// Plays a whole signal, and comes back when its last pulse is over. Nothing can come after it.
    pub async fn play<S: Source>(&mut self, source: &mut S) -> Result<(), Stopped<S::Error>> {
        let mut piece = Piece::new();
        while !piece.is_last {
            poll_fn(|cx| self.poll_left(cx, Piece::AHEAD)).await.map_err(|Late| Stopped::Late)?;
            piece.fill(source).await.map_err(Stopped::Source)?;
            let mut left = piece.pulses();
            while !left.is_empty() {
                let taken = poll_fn(|cx| self.poll_play(cx, left)).await.map_err(|Late| Stopped::Late)?;
                left = left.get(taken..).unwrap_or_default();
            }
        }
        poll_fn(|cx| self.poll_left(cx, 0)).await.map_err(|Late| Stopped::Late)
    }

    /// Leaves the pin at rest, and gives it back.
    pub fn stop(self) -> C {
        let Self { playing, plan: _, pin } = self;
        drop(playing);
        pin
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The timer has nothing yet.
    Filling,
    Playing,
    /// It has all of the signal, or gets it as soon as there is room.
    Ending,
    Late,
}

/// All of it that is the same for every signal, so that it is in flash once.
struct Playing<'b> {
    ring: Ring<'b>,
    /// It is dropped after the transfers.
    quiet: Quiet,
    queue: Queue,
    left: Left,
    /// In beats, for one step of a time in the ring.
    step: u64,
    ahead: u32,
    has_started: bool,
    stage: Stage,
    hear: Option<&'b dyn Fn(Pulse)>,
}

/// How often whoever hears the signal gets what went out of it. A speaker that is asked less often than its memory is
/// long has holes in what it says.
const ALOUD: Duration = Duration::from_millis(4);

impl<'b> Playing<'b> {
    fn new(feed: Feed<'b>, plan: &dyn Plan) -> Self {
        let Feed { dma: Dma { first, second, rings }, request, to: Registers { timer, time, pin } } = feed;
        for place in 0..rings.length() {
            rings.put((place, place), plan.rest());
        }
        let mut quiet = TransferOptions::default();
        quiet.circular = true;
        quiet.complete_transfer_ir = false;
        let mut waking = quiet;
        waking.priority = Priority::High;
        waking.half_transfer_ir = true;
        waking.complete_transfer_ir = true;
        // SAFETY: whoever has the channels has the rings, and their memory is there for ever. The registers are of a timer
        // that the caller has.
        let (times, pins) = unsafe {
            (
                transfer(Channel::new(first, Interrupts), request, rings.first, time, quiet),
                transfer(Channel::new(second, Interrupts), request, rings.second, pin, waking),
            )
        };
        Self {
            queue: Queue::new(rings.length() as u32, plan.ahead()),
            ring: Ring { times, pins, memory: rings },
            quiet: Quiet { timer, pin, rest: plan.rest() },
            left: Left::new(plan.ahead()),
            step: plan.step().into(),
            ahead: plan.ahead(),
            has_started: false,
            stage: Stage::Filling,
            hear: None,
        }
    }

    fn poll_play(
        &mut self,
        cx: &mut Context<'_>,
        plan: &mut dyn Plan,
        pin: &mut dyn Connect,
        pulses: &[Pulse],
    ) -> Poll<Result<usize, Late>> {
        if self.stage == Stage::Ending {
            return Poll::Ready(Err(Late));
        }
        // Before it looks for room, so that none that comes meanwhile is missed.
        self.ring.wake_at_half(cx);
        let taken = self.write(plan, pulses)?;
        if taken > 0 || pulses.is_empty() {
            return Poll::Ready(Ok(taken));
        }
        self.start(pin);
        if self.hear.is_some() {
            wake_after(cx, ALOUD);
        }
        Poll::Pending
    }

    fn poll_left(
        &mut self,
        cx: &mut Context<'_>,
        plan: &mut dyn Plan,
        pin: &mut dyn Connect,
        micros: u32,
    ) -> Poll<Result<(), Late>> {
        let is_end = micros == 0;
        if is_end && self.stage != Stage::Late && self.stage != Stage::Ending {
            plan.end();
            self.stage = Stage::Ending;
        }
        self.ring.wake_at_half(cx);
        self.write(plan, &[])?;
        let (is_there, left) = if is_end {
            (self.queue.is_empty() || self.queue.progress() == Progress::Over, self.left.until_over())
        } else {
            let left = self.left.until_late();
            let wanted = u64::from(micros) * u64::from(PER_MICRO);
            (left <= wanted, left.saturating_sub(wanted))
        };
        if is_there {
            return Poll::Ready(Ok(()));
        }
        self.start(pin);
        // It may still not be over then, because a time of ours is a little less than one of the timer.
        let time = Duration::from_micros((left / u64::from(PER_MICRO)).max(500));
        wake_after(cx, if self.hear.is_some() { time.min(ALOUD) } else { time });
        Poll::Pending
    }

    /// Writes as much as there is, and as fits. It gives how many of the pulses it took.
    fn write(&mut self, plan: &mut dyn Plan, pulses: &[Pulse]) -> Result<usize, Late> {
        self.follow();
        if self.is_late() {
            return self.fail();
        }
        let mut waiting = pulses.iter();
        let room = self.queue.room();
        // Everything goes behind the entry at rest, and the one that takes its place goes last. So the timer sees all of
        // it or nothing.
        let mut first = None;
        let mut count = 0;
        while count < room {
            if let Some(entry) = plan.next() {
                match first {
                    None => first = Some(entry),
                    Some(_) => self.ring.memory.put(self.queue.place(count), entry),
                }
                self.left.wrote(self.length(entry.time));
                count += 1;
            } else if let Some(pulse) = waiting.next() {
                plan.feed(*pulse);
            } else {
                break;
            }
        }
        if let Some(first) = first {
            self.ring.memory.put(self.queue.place(count), plan.rest());
            fence(SeqCst);
            self.ring.memory.put(self.queue.place(0), first);
            fence(SeqCst);
            self.follow();
            if self.queue.progress() != Progress::Playing {
                return self.fail();
            }
            self.queue.wrote(count);
        }
        Ok(pulses.len() - waiting.len())
    }

    /// Whether the timer has nothing any more, and should have.
    fn is_late(&self) -> bool {
        match self.stage {
            Stage::Filling | Stage::Ending => false,
            Stage::Playing => self.queue.progress() != Progress::Playing,
            Stage::Late => true,
        }
    }

    fn fail<T>(&mut self) -> Result<T, Late> {
        self.stage = Stage::Late;
        Err(Late)
    }

    /// Finds out how far the timer is.
    fn follow(&mut self) {
        if !self.has_started {
            return;
        }
        self.queue.follow(self.ring.to_go());
        let now = now();
        let Self { queue, left, ring, step, hear, .. } = self;
        let over = || {
            let place = queue.over()?;
            if let Some(hear) = hear {
                low_and_high(ring.memory.entry(place)).into_iter().for_each(hear);
            }
            Some(length(ring.memory.time(place), *step))
        };
        left.follow(now, core::iter::from_fn(over));
    }

    fn length(&self, time: u32) -> u64 {
        length(time, self.step)
    }

    fn start(&mut self, pin: &mut dyn Connect) {
        if self.has_started {
            return;
        }
        self.has_started = true;
        if self.stage == Stage::Filling {
            self.stage = Stage::Playing;
        }
        // The first entry. A field runs all the time, and stands still from here to the start, for a few beats in the part
        // of a wave that is off.
        let timer = self.quiet.timer;
        timer.cr1().modify(|w| w.set_cen(false));
        timer.dier().modify(|w| w.set_ude(true));
        self.ring.step(timer);
        pin.connect();
        for _ in 0..self.ahead {
            self.ring.step(timer);
        }
        self.left.start(now());
        timer.cr1().modify(|w| w.set_cen(true));
    }
}

/// In beats, and it never goes around.
fn now() -> u64 {
    Instant::now().as_micros() * u64::from(PER_MICRO)
}

/// How many beats an entry with this time lasts.
fn length(time: u32, step: u64) -> u64 {
    (u64::from(time) + 1) * step
}

/// # Safety
///
/// Only for whoever has the memory, which has to be there for as long as DMA goes on, and for a register that is written
/// in this way.
unsafe fn transfer<'b>(
    mut channel: Channel<'b>,
    request: Request,
    from: &'b [AtomicU32],
    to: Reg<u32, RW>,
    options: TransferOptions,
) -> Transfer<'b> {
    let from: *const [u32] = core::ptr::slice_from_raw_parts(from.as_ptr().cast(), from.len());
    // SAFETY: the caller sees to it. The transfer has the channel itself and no reference to the variable, which ends here.
    unsafe {
        let transfer = channel.write_raw(request, from, to.as_ptr(), options);
        mem::transmute::<Transfer<'_>, Transfer<'b>>(transfer)
    }
}

impl Rings<'_> {
    fn put(&self, (time, pin): (usize, usize), entry: Entry) {
        self.first[time].store(entry.time, Relaxed);
        self.second[pin].store(entry.pin, Relaxed);
    }

    fn time(&self, place: usize) -> u32 {
        self.first[place].load(Relaxed)
    }

    /// Of a plan that has both of its parts at the same place.
    fn entry(&self, place: usize) -> Entry {
        Entry { time: self.time(place), pin: self.second[place].load(Relaxed) }
    }
}

struct Ring<'b> {
    times: Transfer<'b>,
    pins: Transfer<'b>,
    memory: Rings<'b>,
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

    /// Wakes the task when DMA gets to the middle of the ring, or to its end.
    fn wake_at_half(&mut self, cx: &mut Context<'_>) {
        // It goes round and round, so it is never ready. This is how it wakes a task.
        let _ = Pin::new(&mut self.pins).poll(cx);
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
