// SPDX-License-Identifier: GPL-3.0-only

//! What an app does with cards of 125 kHz, contact keys and 1-Wire: the part of [`Drivers`](oxiflipper_sandbox::Drivers)
//! for them, with all that depends on order and time. The hardware behind it is a [`Host`].
//!
//! [`Hand`] answers the calls of the app, and answers them at once: what takes time is a job. [`AppCards::keep`] runs the
//! jobs, and is polled by the task that has the rest of this too, also while the app is busy or hangs. What comes of them
//! is in [`AppCards::next`].
//!
//! There is one antenna, with the contact on it, and one set of timers for all of it. So one part of the app has them at a
//! time, and another one hears that it is [in use by the app](oxiflipper_kit::By::App). Somebody else who waits for them
//! gets them at once, and the app hears that they are lost.

#![no_std]
#![forbid(unsafe_code)]

mod antenna;
mod contact;
mod hand;
mod host;
mod news;
mod place;
mod state;
mod wire;

use core::{cell::RefCell, convert::Infallible, future::Future, future::poll_fn, pin::Pin, pin::pin, task::Poll};

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_sync::{
    blocking_mutex::raw::NoopRawMutex,
    mutex::{Mutex, MutexGuard},
};
use oxiflipper_calls::{REQUEST, put_pin_news};
use oxiflipper_kit::{By, Ending, Lasts, Leaves, News, Part, Refusal};
use oxiflipper_ports::{Heard as Pulses, Permit, WakerSlot};
use oxiflipper_sandbox::{Act, Window, serve};
use oxiflipper_signal::Pulse;

pub use hand::Hand;
pub use host::{Heard, Host, Master, Served};
pub use news::Room;
pub use place::Memory;

use news::Item;
use place::Place;
use state::{Bench, Job, State, Wire};

/// All that one app has of these parts.
pub struct AppCards<'m, H: Host> {
    host: H,
    state: RefCell<State<H>>,
    /// The one place for what is long. A job has it, or a call that makes sure that none runs.
    place: Mutex<NoopRawMutex, Place<'m>>,
    runner: WakerSlot,
    app: WakerSlot,
    hand: WakerSlot,
}

/// A key began it, which was looked at before there was a [`Job::Begun`].
struct Began;

impl Permit for Began {}

/// What the app hears next. The longer ones are in the [`Room`].
enum Next {
    Pulses(Part, usize),
    Item(Item),
    /// The command, and how many bytes came after it.
    Told(u8, usize),
}

impl<'m, H: Host> AppCards<'m, H> {
    /// The memory is for the waves that an app gives, what is said to a key, and what is in one.
    pub const fn new(host: H, memory: &'m mut Memory) -> Self {
        Self {
            host,
            state: RefCell::new(State::NEW),
            place: Mutex::new(Place::new(memory)),
            runner: WakerSlot::new(),
            app: WakerSlot::new(),
            hand: WakerSlot::new(),
        }
    }

    /// What does the app's work. There is one at a time, and with it goes all that it began.
    pub const fn hand(&self) -> Hand<'_, 'm, H> {
        Hand::new(self)
    }

    /// Does what the app behind this window asks for, and tells it what comes of it. It goes on beside
    /// [`keep`](Self::keep), for as long as the app is open.
    pub async fn serve(&self, window: &Window, room: &mut Room) -> Infallible {
        let mut person = |act| match act {
            Act::Locks(is_locked) => self.lock(is_locked),
            Act::Leaves(how) => self.leave(how),
            Act::Key(false) => self.key_up(),
            Act::Key(true) => {}
        };
        let news = async {
            loop {
                if let Some(news) = window.idle(self.next(room)).await {
                    window.tell(&news, put_pin_news);
                }
            }
        };
        let (mut hand, mut answer) = (self.hand(), [0; REQUEST]);
        match select3(window.watch(&mut person), serve(window, &mut hand, &mut answer), news).await {
            Either3::First(never) | Either3::Second(never) | Either3::Third(never) => never,
        }
    }

    /// Under the lock what a key began is over. What the app listens to rests, and goes on after it.
    pub fn lock(&self, is_locked: bool) {
        self.with(|state| state.lock(is_locked));
    }

    /// The person went back, or opened the panel.
    pub fn leave(&self, how: Leaves) {
        self.with(|state| state.leave(how));
    }

    /// The key came up that the app last heard of. What is [`WhileHeld`](Lasts::WhileHeld) ends.
    pub fn key_up(&self) {
        self.with(State::key_up);
    }

    /// How long that lasts which the person has to see and can stop with Back.
    pub fn sending(&self) -> Option<Lasts> {
        self.state.borrow().sending()
    }

    /// Waits for the next thing to tell the app. Nothing is lost when this is dropped.
    pub async fn next<'r>(&self, room: &'r mut Room) -> News<'r> {
        let next = poll_fn(|cx| {
            self.app.register(cx.waker());
            let state = &mut *self.state.borrow_mut();
            let is_locked = state.is_locked;
            if let Some(part) = state.user.filter(|_| !is_locked && state.count > 0) {
                let count = core::mem::take(&mut state.count);
                room.pulses[..count].copy_from_slice(&state.pulses[..count]);
                self.runner.wake();
                return Poll::Ready(Next::Pulses(part, count));
            }
            if let Some(item) = state.news.take(|item| !is_locked || item.is_end()) {
                self.runner.wake();
                return Poll::Ready(Next::Item(item));
            }
            if !is_locked
                && let Wire::Chip(chip) = &mut state.wire
                && let Poll::Ready(heard) = chip.poll_told(cx)
            {
                return Poll::Ready(match heard {
                    Heard::Told(told) => {
                        let bytes = told.bytes();
                        room.bytes[..bytes.len()].copy_from_slice(bytes);
                        Next::Told(told.code, bytes.len())
                    }
                    Heard::Lost => Next::Item(Item::Broken(Part::OneWire)),
                });
            }
            Poll::Pending
        });
        match next.await {
            Next::Pulses(part, count) => News::Pulses(part, &room.pulses[..count]),
            Next::Item(item) => item.news(),
            Next::Told(code, count) => News::Told(code, &room.bytes[..count]),
        }
    }

    /// Runs the jobs, and lets go of what somebody else needs.
    pub async fn keep(&self) -> Infallible {
        match select(self.work(), self.look_after()).await {
            Either::First(never) | Either::Second(never) => never,
        }
    }

    async fn work(&self) -> Infallible {
        loop {
            let (part, mut bench) = poll_fn(|cx| {
                self.runner.register(cx.waker());
                let mut state = self.state.borrow_mut();
                let Some(part) = state.user.filter(|part| state.job(*part).is_some()) else { return Poll::Pending };
                match core::mem::replace(&mut state.bench, Bench::Out) {
                    Bench::Here(bench) => Poll::Ready((part, bench)),
                    other => {
                        state.bench = other;
                        Poll::Pending
                    }
                }
            })
            .await;
            if part == Part::Rfid {
                self.host.with_coil(&mut bench, async |coil| self.at_the_antenna(coil).await).await;
            } else {
                self.at_the_contact(&mut self.host.contact(&mut bench)).await;
            }
            self.with(|state| state.put_back(bench));
        }
    }

    async fn look_after(&self) -> Infallible {
        poll_fn(|cx| {
            self.runner.register(cx.waker());
            let state = &mut *self.state.borrow_mut();
            let has_bench = !matches!(state.bench, Bench::Free) && state.user.is_some();
            let mut is_lost = has_bench && pin!(self.host.wanted()).poll(cx).is_ready();
            if is_lost {
                state.lose(Refusal::InUse(By::Other));
            }
            let by = match &mut state.wire {
                Wire::Master(master) => master.poll_lost(cx),
                Wire::Chip(chip) => chip.poll_lost(cx),
                Wire::None | Wire::Out(_) => Poll::Pending,
            };
            if let Poll::Ready(by) = by {
                state.lose_wire(by);
                is_lost = true;
            }
            if is_lost {
                self.wake();
            }
            Poll::Pending
        })
        .await
    }

    fn wake(&self) {
        self.runner.wake();
        self.app.wake();
        self.hand.wake();
    }

    /// Whoever waits for a change looks again.
    fn with<R>(&self, act: impl FnOnce(&mut State<H>) -> R) -> R {
        let result = act(&mut self.state.borrow_mut());
        self.wake();
        result
    }

    /// The job that should run with this part, and what [`changed`](Self::changed) wants to know of it.
    fn job(&self, part: Part) -> Option<(u32, Job)> {
        let state = self.state.borrow();
        Some((state.turn, state.job(part)?))
    }

    /// Ready once another job should run in the place of this one.
    async fn changed(&self, turn: u32) {
        poll_fn(|cx| {
            self.runner.register(cx.waker());
            if self.state.borrow().turn == turn { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
    }

    /// Runs what a key began, until it is over or something else should run.
    async fn run(&self, turn: u32, work: Pin<&mut impl Future<Output = Ending>>) {
        if let Either::Second(how) = select(self.changed(turn), work).await {
            self.with(|state| {
                if state.turn == turn {
                    state.end(how)
                }
            });
        }
    }

    fn say(&self, item: Item) {
        self.with(|state| state.news.push(item));
    }

    /// Gives the app what was heard, once it took what was heard before. Meanwhile the driver keeps what comes.
    async fn give(&self, heard: Pulses, pulses: &[Pulse]) {
        poll_fn(|cx| {
            self.runner.register(cx.waker());
            let state = &mut *self.state.borrow_mut();
            let Some(part) = state.user else { return Poll::Pending };
            let broken = Item::Broken(part);
            match heard {
                Pulses::Silence => return Poll::Ready(()),
                // It belongs between the pulses before it and those after it.
                _ if state.news.has(&broken) => return Poll::Pending,
                Pulses::Lost if state.count > 0 => return Poll::Pending,
                Pulses::Lost => state.news.push(broken),
                Pulses::Pulses(count) => {
                    let Some(room) = state.pulses.get_mut(state.count..state.count + count) else {
                        return Poll::Pending;
                    };
                    room.copy_from_slice(&pulses[..count]);
                    state.count += count;
                }
            }
            self.app.wake();
            Poll::Ready(())
        })
        .await;
    }

    /// Ready once no job has the bench, if the app has no use for it any more.
    async fn at_rest(&self) {
        poll_fn(|cx| {
            self.hand.register(cx.waker());
            let state = self.state.borrow();
            if matches!(state.bench, Bench::Out) && state.user.is_none() { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
    }

    /// Has every job rest until this is dropped, and gives the memory that they use.
    async fn hold(&self) -> Hold<'_, 'm, H> {
        self.with(|state| {
            state.is_paused = true;
            state.turn += 1;
        });
        let paused = Paused(self);
        poll_fn(|cx| {
            self.hand.register(cx.waker());
            if matches!(self.state.borrow().bench, Bench::Out) { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
        Hold { place: self.place.lock().await, _paused: paused }
    }
}

struct Hold<'a, 'm, H: Host> {
    place: MutexGuard<'a, NoopRawMutex, Place<'m>>,
    /// Dropped after the memory, so that a job finds it free.
    _paused: Paused<'a, 'm, H>,
}

struct Paused<'a, 'm, H: Host>(&'a AppCards<'m, H>);

impl<H: Host> Drop for Paused<'_, '_, H> {
    fn drop(&mut self) {
        self.0.with(|state| {
            state.is_paused = false;
            state.turn += 1;
        });
    }
}
