// SPDX-License-Identifier: GPL-3.0-only

//! The one stack for what only goes step after step: it reads a file, then the next one, and writes a third. Such work is
//! plain code, and [`errand`] runs it for any task, without memory of its own for it. What is long or waits for a person
//! has its own stack, in the arena: docs/architecture/waiting.md says what goes where.

use core::{
    cell::UnsafeCell,
    mem::MaybeUninit,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use embassy_futures::yield_now;
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    semaphore::{FairSemaphore, Semaphore},
};
use oxiflipper_ports::{Errands, Here, Stand, Stop};

use crate::stand::Stack;

/// In words. `cargo budget --stack` says what it needs.
const SIZE: usize = 4096 / 4;

/// How many can wait for it. One more asks again and again until there is a place in the line.
const PLACES: usize = 12;

struct Place(UnsafeCell<MaybeUninit<Stack<SIZE>>>);

// SAFETY: only `turn` touches it, and only who has `TURN` gets there.
unsafe impl Sync for Place {}

/// Nothing sets it to zero at the start.
#[unsafe(link_section = ".uninit.errand")]
static PLACE: Place = Place(UnsafeCell::new(MaybeUninit::uninit()));
static IS_PAINTED: AtomicBool = AtomicBool::new(false);
static TURN: FairSemaphore<CriticalSectionRawMutex, PLACES> = FairSemaphore::new(1);

/// Runs this on that stack when it is its turn, and gives what it gives. Who asked first goes first, so this is for what is
/// over in about a tenth of a second.
///
/// No errand asks for another one, and nobody asks for one while they have a turn with what an errand may want too, such as
/// the card: each would wait for the other for good.
///
/// When this is dropped, everything that the work waits for from then on is [`Stopped`](oxiflipper_ports::Stopped) at once,
/// and it runs to its end.
#[allow(dead_code, reason = "who has something to stop it with goes to `Worker`")]
pub async fn errand<T>(work: impl FnOnce(Stand<'_>) -> T) -> T {
    Worker.run(&Stop::new(), work).await
}

/// The same for code that does not know the firmware.
pub struct Worker;

impl Errands for Worker {
    async fn run<T>(&self, stop: &Stop, work: impl FnOnce(Stand<'_>) -> T) -> T {
        let (mut work, mut done) = (Some(work), None);
        turn(&mut |here| done = work.take().map(|work| work(Stand::new(here, stop)))).await;
        defmt::unwrap!(done)
    }
}

async fn turn(work: &mut dyn FnMut(&dyn Here)) {
    let _turn = loop {
        match TURN.acquire(1).await {
            Ok(turn) => break turn,
            Err(_) => yield_now().await,
        }
    };
    // SAFETY: nobody else has it until `_turn` is dropped, which comes after the work.
    let place = unsafe { &mut *PLACE.0.get() };
    let stack = if IS_PAINTED.swap(true, Relaxed) {
        // SAFETY: it was painted the first time.
        unsafe { place.assume_init_mut() }
    } else {
        Stack::paint(place)
    };
    stack.ride(work).await;
}

/// How many bytes of it were never used. Only while no errand is on it.
#[allow(dead_code, reason = "only a trial asks")]
pub fn left() -> Option<usize> {
    let _turn = TURN.try_acquire(1)?;
    // SAFETY: as in `turn`.
    IS_PAINTED.load(Relaxed).then(|| unsafe { (*PLACE.0.get()).assume_init_mut() }.left())
}
