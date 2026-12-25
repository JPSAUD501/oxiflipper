// SPDX-License-Identifier: GPL-3.0-only

//! An area as whoever writes it sees it, and as the firmware does.

use core::cell::{Cell, RefCell};
use core::convert::Infallible;
use core::future::{Future, poll_fn};
use core::pin::{Pin, pin};
use core::task::{Context, Poll};

use embassy_futures::yield_now;
use oxiflipper_design::{Touch, View};
use oxiflipper_ui::Change;

use crate::ports::Ports;

/// One area: its screens, and the work that they want from the device. Its default is how it opens. That is no constant,
/// because one would be in the file with every byte that a large area has, also where nothing is yet.
pub trait Area: Default + 'static {
    /// What it wants the device to do.
    type Work: Copy + PartialEq;
    /// What that work says back.
    type Event;
    /// What is too large for a screen and stays from one work to the next.
    type Held: Default;

    /// Shows the screen that is on to whoever asks: the painter, or the tree that an agent reads.
    fn show(&self, to: &mut dyn FnMut(&View<'_>));

    /// `is_ok` is whether the touch does what the picture says OK does.
    fn touch(&mut self, touch: Touch, is_ok: bool) -> Step;

    /// Follows from the screen that is on. It starts when this asks for it, and is dropped as soon as this asks for
    /// something else. So a work is over when what it says at its end changes this, and starts again when it does not.
    fn work(&self) -> Option<Self::Work>;

    fn heard(&mut self, event: Self::Event) -> Change;

    fn run(
        work: Self::Work,
        held: &mut Self::Held,
        ports: &mut Ports<'_>,
        desk: &Desk<Self>,
    ) -> impl Future<Output = Self::Event>;
}

/// What a touch did.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Here(Change),
    Leave,
}

/// An area with its types gone, so that its code can be somewhere else. Nobody writes one: [`Opened`] is it for all.
pub trait Door {
    fn show(&self, to: &mut dyn FnMut(&View<'_>));

    fn touch(&mut self, touch: Touch, is_ok: bool) -> Step;

    /// Lets the work go on, and says the next thing that it changed on the screen. Call it after each touch, because that
    /// is what the work follows from, and whenever the waker is called. There may be a change each time, so whoever calls
    /// it gives way between two.
    fn poll(&mut self, context: &mut Context<'_>) -> Poll<Change>;
}

/// Where the screens and the work of an area meet. The work only gets there between two touches, so neither ever waits
/// for the other.
pub struct Desk<A> {
    area: RefCell<A>,
    changed: Cell<Option<Change>>,
}

impl<A: Area> Desk<A> {
    /// Something that the work found on its way. What it says at its end is what it returns. This waits until the firmware
    /// has the change before it, so none is lost, and a work that never waits for anything else still gives way.
    pub async fn tell(&self, event: A::Event) {
        while self.changed.get().is_some() {
            yield_now().await;
        }
        self.changed.set(Some(self.area.borrow_mut().heard(event)));
    }

    fn work(&self) -> Option<A::Work> {
        self.area.borrow().work()
    }
}

impl<A: Area> Default for Desk<A> {
    fn default() -> Self {
        Self { area: RefCell::default(), changed: Cell::new(None) }
    }
}

/// Does what the area wants, for as long as it is open. No waker is needed for a touch: see [`Door::poll`].
pub async fn live<A: Area>(desk: &Desk<A>, held: &mut A::Held, mut ports: Ports<'_>) -> Infallible {
    loop {
        let work = poll_fn(|_| desk.work().map_or(Poll::Pending, Poll::Ready)).await;
        let mut running = pin!(async { desk.tell(A::run(work, held, &mut ports, desk).await).await });
        let is_wanted = || desk.work() == Some(work);
        poll_fn(|context| if is_wanted() { running.as_mut().poll(context) } else { Poll::Ready(()) }).await;
    }
}

/// An area that is open, whether its code is in flash, in a module or on a computer.
pub struct Opened<'a, A, F> {
    pub desk: &'a Desk<A>,
    /// What [`live`] gives for the same desk.
    pub live: Pin<&'a mut F>,
}

impl<A: Area, F: Future<Output = Infallible>> Door for Opened<'_, A, F> {
    fn show(&self, to: &mut dyn FnMut(&View<'_>)) {
        self.desk.area.borrow().show(to);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool) -> Step {
        self.desk.area.borrow_mut().touch(touch, is_ok)
    }

    fn poll(&mut self, context: &mut Context<'_>) -> Poll<Change> {
        let Poll::Pending = self.live.as_mut().poll(context);
        self.desk.changed.take().map_or(Poll::Pending, Poll::Ready)
    }
}
