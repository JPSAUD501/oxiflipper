// SPDX-License-Identifier: GPL-3.0-only

//! One future that is polled in an interrupt of its own, more urgent than the tasks and their drivers, while a task waits
//! for it. The Flipper as a card needs it: a card has 86 microseconds for an answer, and a task that draws keeps the
//! others waiting for longer than that.
//!
//! What it takes to share something between the two is asked for by the types. Everything that the future holds is
//! [`Send`], so a cell without a lock does not compile there. The rest is in docs/architecture/jobs.md.

use core::{
    future::{Future, poll_fn},
    marker::PhantomData,
    mem::transmute,
    pin::{Pin, pin},
    ptr::NonNull,
    task::Poll,
};

use cortex_m::asm;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
    waitqueue::AtomicWaker,
};

type Work<'a> = dyn Future<Output = ()> + Send + 'a;

/// What the interrupt polls. Only [`Lent`] puts something here.
static GUEST: CriticalSectionMutex<Option<Guest>> = CriticalSectionMutex::new(None);
/// Of the one task that runs in the interrupt.
static HOST: AtomicWaker = AtomicWaker::new();
/// The Flipper has nothing to touch, so the interrupt of the part for that is free. It is an executor of Embassy because
/// only its tasks can wait for a time.
static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn TSC() {
    // SAFETY: only this interrupt calls it, and it is masked until the executor starts.
    unsafe { EXECUTOR.on_interrupt() }
}

#[derive(Clone, Copy)]
struct Guest(NonNull<Work<'static>>);

// SAFETY: it points to something that is `Send`, and only the interrupt uses it.
unsafe impl Send for Guest {}

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
async fn host() {
    poll_fn(|context| {
        HOST.register(context.waker());
        if let Some(Guest(mut guest)) = GUEST.lock(|slot| *slot) {
            // SAFETY: it is there and pinned while it is in the slot, and `Lent` has it borrowed for nobody else.
            let guest = unsafe { Pin::new_unchecked(guest.as_mut()) };
            if guest.poll(context).is_ready() {
                GUEST.lock(|slot| *slot = None);
            }
        }
        Poll::Pending
    })
    .await
}

/// The right to have something polled in that interrupt. There is one, so nothing else keeps it waiting.
pub struct Urgent(());

impl Urgent {
    /// Only for who takes the chip apart. The task is there from then on, and not from the first work, because whoever has a
    /// work may be code from the card, and the interrupt can keep nothing of that.
    pub fn start() -> Self {
        EXECUTOR.start(interrupt::TSC).spawn(defmt::unwrap!(host()));
        Self(())
    }

    /// Waits until the work is done, which happens in the interrupt. Dropped before that, the work stops where it waits,
    /// and is dropped by the task. The interrupt is off after it.
    pub async fn run<W: Future<Output: Send> + Send + ?Sized>(&mut self, work: Pin<&mut W>) -> W::Output {
        let done = Signal::<CriticalSectionRawMutex, _>::new();
        let work = pin!(async { done.signal(work.await) });
        let _lent = Lent::new(work);
        done.wait().await
    }
}

/// The work, while the interrupt has it.
///
/// It is not `Send`, and neither is the future that holds it: the task that lends is the one that takes back. Tasks are
/// less urgent than this interrupt, so none of them ever sees a poll that is halfway.
struct Lent<'a>(PhantomData<(Pin<&'a mut Work<'a>>, *const ())>);

impl<'a> Lent<'a> {
    fn new(work: Pin<&'a mut Work<'a>>) -> Self {
        // SAFETY: it stays where it is, as whoever polls it knows.
        let work = NonNull::from(unsafe { work.get_unchecked_mut() });
        // SAFETY: only the lifetime changes. The slot is empty again before the borrow ends, because this is dropped by
        // then: it lives in a pinned future, which safe code can only leak on a heap, and there is none.
        let guest = Guest(unsafe { transmute::<NonNull<Work<'a>>, NonNull<Work<'static>>>(work) });
        GUEST.lock(|slot| *slot = Some(guest));
        HOST.wake();
        // SAFETY: nobody counts on it being masked but `drop`, and that comes later.
        unsafe { interrupt::TSC.enable() };
        Self(PhantomData)
    }
}

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        interrupt::TSC.disable();
        // One that is already on its way comes before the next line.
        asm::dsb();
        asm::isb();
        GUEST.lock(|slot| *slot = None);
    }
}
