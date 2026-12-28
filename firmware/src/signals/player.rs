// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::Pin,
    sync::atomic::{
        AtomicU16, AtomicU32,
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
use oxiflipper_edges::{Entry, Left, PER_MICRO, Plan, Progress, Queue, Width};
use oxiflipper_ports::{Late, Piece};
use oxiflipper_signal::{Pulse, Source};

use super::{Dma, Rings, wake_after, write};
use crate::{
    held::{Held, keep_still},
    interrupts::Interrupts,
};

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
        Self { playing: Playing::new(feed, &plan, Width::ThirtyTwo), plan, pin: connect }
    }

    /// The same for a plan whose numbers all fit in sixteen bits. The rings hold two entries in each place.
    pub fn new_dense(feed: Feed<'b>, plan: P, connect: C) -> Self {
        Self { playing: Playing::new(feed, &plan, Width::Sixteen), plan, pin: connect }
    }

    /// Has somebody hear each pulse once it went out. The first one makes pulses of an entry of the plan again.
    pub fn aloud(mut self, pulses: fn(Entry) -> [Pulse; 2], hear: Option<&'b dyn Fn(Pulse)>) -> Self {
        self.playing.hear = hear.map(|hear| (pulses, hear));
        self
    }

    /// Takes the pulses that come next, as many as there is room for and at least one, or wakes the task when there is
    /// room.
    pub fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.playing.poll_play(cx, &mut self.plan, &mut self.pin, pulses)
    }

    /// The same for whoever gives all that it has. It takes no more than [`play`] would ask for, and then nothing until
    /// that would ask again.
    pub fn poll_feed(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.playing.poll_feed(cx, &mut self.plan, &mut self.pin, pulses)
    }

    /// How many steps the timer made since the first entry. `counter` is how many of them are in the one that it is at. It
    /// goes around.
    pub fn steps(&mut self, counter: impl Fn() -> u32) -> u32 {
        self.playing.steps(&counter)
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
    /// In steps, for all entries that are over. It goes around.
    over: u32,
    /// In beats, for one step of a time in the ring.
    step: u64,
    ahead: u32,
    has_started: bool,
    /// It has enough for now, for whoever gives all that it has.
    is_full: bool,
    stage: Stage,
    hear: Option<Hear<'b>>,
    _still: Held,
}

type Hear<'b> = (fn(Entry) -> [Pulse; 2], &'b dyn Fn(Pulse));

/// How often whoever hears the signal gets what went out of it. A speaker that is asked less often than its memory is
/// long has holes in what it says.
const ALOUD: Duration = Duration::from_millis(4);

impl<'b> Playing<'b> {
    fn new(feed: Feed<'b>, plan: &dyn Plan, width: Width) -> Self {
        let Feed { dma: Dma { first, second, rings }, request, to: Registers { timer, time, pin } } = feed;
        let memory = Memory::new(&rings, width);
        for place in 0..memory.length() {
            memory.put((place, place), plan.rest());
        }
        let mut quiet = TransferOptions::default();
        quiet.circular = true;
        quiet.complete_transfer_ir = false;
        let mut waking = quiet;
        waking.priority = Priority::High;
        waking.half_transfer_ir = true;
        waking.complete_transfer_ir = true;
        let (first, second) = (Channel::new(first, Interrupts), Channel::new(second, Interrupts));
        // SAFETY: whoever has the channels has the rings, and their memory is there for ever. The registers are of a timer
        // that the caller has.
        let (times, pins) = unsafe {
            match memory {
                Memory::Whole(times, pins) => (
                    write::<_, u32>(first, request, times, time, quiet),
                    write::<_, u32>(second, request, pins, pin, waking),
                ),
                Memory::Halves(times, pins) => (
                    write::<_, u16>(first, request, times, time, quiet),
                    write::<_, u16>(second, request, pins, pin, waking),
                ),
            }
        };
        Self {
            queue: Queue::new(memory.length() as u32, plan.ahead()),
            ring: Ring { times, pins, memory },
            quiet: Quiet { timer, pin, rest: plan.rest() },
            left: Left::new(plan.ahead()),
            over: 0,
            step: plan.step().into(),
            ahead: plan.ahead(),
            has_started: false,
            is_full: false,
            stage: Stage::Filling,
            hear: None,
            _still: keep_still(),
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

    fn poll_feed(
        &mut self,
        cx: &mut Context<'_>,
        plan: &mut dyn Plan,
        pin: &mut dyn Connect,
        pulses: &[Pulse],
    ) -> Poll<Result<usize, Late>> {
        const AHEAD: u64 = Piece::AHEAD as u64 * PER_MICRO as u64;
        const MOST: u64 = AHEAD + Piece::LENGTH as u64 * PER_MICRO as u64;

        self.write(plan, &[])?;
        // A card that turns the phase makes room for the next pulse faster than anybody can bring it. If that was enough to
        // go on, nobody else would have a turn, so it has to be a good part of the ring.
        let has_room = self.queue.room() >= self.ring.memory.length() as u32 / 8;
        self.is_full &= self.left.until_late() > AHEAD || !has_room;
        let pulses = Piece::of(pulses, (MOST.saturating_sub(self.left.until_late()) / u64::from(PER_MICRO)) as u32);
        if !self.is_full
            && !pulses.is_empty()
            && let Poll::Ready(taken) = self.poll_play(cx, plan, pin, pulses)?
        {
            self.is_full = taken < pulses.len() || self.left.until_late() >= MOST;
            return Poll::Ready(Ok(taken));
        }
        self.is_full = true;
        self.ring.wake_at_half(cx);
        self.start(pin);
        let left = self.left.until_late();
        let wait = if left > AHEAD { left - AHEAD } else { left / 8 };
        wake_after(cx, Duration::from_micros((wait / u64::from(PER_MICRO)).max(500)));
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
        self.follow_to(self.ring.to_go());
    }

    fn follow_to(&mut self, to_go: u32) {
        if !self.has_started {
            return;
        }
        self.queue.follow(to_go);
        let now = now();
        let Self { queue, left, ring, step, over, hear, .. } = self;
        let next = || {
            let place = queue.over()?;
            if let Some((pulses, hear)) = hear {
                pulses(ring.memory.entry(place)).into_iter().for_each(hear);
            }
            let time = ring.memory.time(place);
            *over = over.wrapping_add(time.wrapping_add(1));
            Some(length(time, *step))
        };
        left.follow(now, core::iter::from_fn(next));
        left.is_at(queue.out().map_or(0, |place| length(ring.memory.time(place), *step)));
    }

    fn steps(&mut self, counter: &dyn Fn() -> u32) -> u32 {
        let (to_go, steps) = loop {
            let (to_go, steps) = (self.ring.to_go(), counter());
            // Both are of the same entry only if none ended in between.
            if self.ring.to_go() == to_go {
                break (to_go, steps);
            }
        };
        self.follow_to(to_go);
        self.over.wrapping_add(steps)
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
pub(crate) fn now() -> u64 {
    Instant::now().as_micros() * u64::from(PER_MICRO)
}

/// How many beats an entry with this time lasts.
fn length(time: u32, step: u64) -> u64 {
    (u64::from(time) + 1) * step
}

/// The rings as entries, the times and then the pins. DMA fills the upper half of a register with zeros when it brings only
/// the lower one.
#[derive(Clone, Copy)]
enum Memory<'b> {
    Whole(&'b [AtomicU32], &'b [AtomicU32]),
    Halves(&'b [AtomicU16], &'b [AtomicU16]),
}

impl<'b> Memory<'b> {
    fn new(rings: &Rings<'b>, width: Width) -> Self {
        let halves = |ring: &'b [AtomicU32]| {
            // SAFETY: two halves are as large as a whole, need no more alignment, and any bits are a number. For as long as
            // they are lent, nobody sees the ring as whole ones: it is in the hands of this player.
            unsafe { core::slice::from_raw_parts(ring.as_ptr().cast::<AtomicU16>(), 2 * ring.len()) }
        };
        match width {
            Width::ThirtyTwo => Self::Whole(rings.first, rings.second),
            Width::Sixteen => Self::Halves(halves(rings.first), halves(rings.second)),
        }
    }

    const fn length(&self) -> usize {
        match self {
            Self::Whole(times, _) => times.len(),
            Self::Halves(times, _) => times.len(),
        }
    }

    fn put(&self, (time, pin): (usize, usize), entry: Entry) {
        match self {
            Self::Whole(times, pins) => {
                times[time].store(entry.time, Relaxed);
                pins[pin].store(entry.pin, Relaxed);
            }
            Self::Halves(times, pins) => {
                times[time].store(entry.time as u16, Relaxed);
                pins[pin].store(entry.pin as u16, Relaxed);
            }
        }
    }

    fn time(&self, place: usize) -> u32 {
        match self {
            Self::Whole(times, _) => times[place].load(Relaxed),
            Self::Halves(times, _) => times[place].load(Relaxed).into(),
        }
    }

    /// Of a plan that has both of its parts at the same place.
    fn entry(&self, place: usize) -> Entry {
        let pin = match self {
            Self::Whole(_, pins) => pins[place].load(Relaxed),
            Self::Halves(_, pins) => pins[place].load(Relaxed).into(),
        };
        Entry { time: self.time(place), pin }
    }
}

struct Ring<'b> {
    times: Transfer<'b>,
    pins: Transfer<'b>,
    memory: Memory<'b>,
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
