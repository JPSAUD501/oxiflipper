// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    future::{pending, poll_fn},
    mem,
    task::{Context, Poll},
};

use embassy_futures::select::select;
use embassy_sync::waitqueue::MultiWakerRegistration;
use embassy_time::{Instant, Timer};
use oxiflipper_bluetooth::Address;
use oxiflipper_hid::{Keyboard as Keys, Lamps, Mouse, Name, Report, Slots, UsbIdentity};
use oxiflipper_ports::{
    Gone, Keyboard, Me, NotReady,
    computer::{self, Asker, Computer, Down, Role, State, Way},
};

use crate::{Owner, Standing, Ways, What, Wire, desk::Desk};

/// How many can wait for something here at once. When there are more, all of them look again.
const WAITING: usize = 6;

/// The one keyboard. Everybody who has a reference to it runs on one executor.
///
/// It needs [`run`](Self::run), and a [`serve`](Self::serve) for each way.
pub struct Typist<W> {
    inner: RefCell<Inner<W>>,
    bell: RefCell<MultiWakerRegistration<WAITING>>,
}

struct Inner<W> {
    desk: Desk,
    ways: W,
}

/// One [`serve`](Typist::serve).
struct Serving<'t, W> {
    typist: &'t Typist<W>,
    turn: u32,
    step: Step,
    /// The desk knows that a computer listens.
    has_arrived: bool,
    lamps: Option<Lamps>,
}

enum Step {
    /// Nobody listens yet.
    Waits,
    /// Keys may still be down there from before it went away, or from this turn when it `ends`. So many of
    /// [`NOTHING_DOWN`] were sent, and this goes before the next.
    LetsGo {
        first: Option<Report>,
        sent: usize,
        ends: bool,
    },
    Settles,
    Carries(Option<Report>),
    /// It took no more, and is about to be gone.
    Leaves,
}

/// Lets go of all that a computer may think is down. It does no harm where nothing is.
const NOTHING_DOWN: [fn() -> Report; 3] =
    [|| Report::Keyboard(Keys::default()), || Report::Media(Slots::default()), || Report::Mouse(Mouse::default())];

impl<W> Typist<W> {
    /// The address and the name are the device's own. Those of the keyboard come from them.
    pub fn new(ways: W, address: Address, name: Name<19>) -> Self {
        let desk = Desk::new(address, name);
        Self { inner: RefCell::new(Inner { desk, ways }), bell: RefCell::new(MultiWakerRegistration::new()) }
    }

    /// The device's own name. A keyboard that is on already keeps the one that it has.
    pub fn set_name(&self, name: Name<19>) {
        self.inner.borrow_mut().desk.set_name(name);
    }

    /// Who the computer sees on the cable when a remote asks for the identity of BadUSB, from the next one on.
    pub fn set_badusb(&self, identity: UsbIdentity) {
        self.inner.borrow_mut().desk.set_badusb(identity);
    }

    /// For what the ways need once the keyboard is where it stays.
    pub fn change_ways<T>(&self, change: impl FnOnce(&mut W) -> T) -> T {
        change(&mut self.inner.borrow_mut().ways)
    }

    /// For whoever plays the turns: which one it is now, if the keyboard is on a way.
    pub fn turn(&self) -> Option<(u32, What)> {
        let desk = &self.inner.borrow().desk;
        desk.what().map(|what| (desk.turn(), what))
    }

    /// The next turn on this way, or the one that there is.
    pub async fn turn_on(&self, way: Way) -> u32 {
        self.until(|desk| desk.what().filter(|what| what.way() == way).map(|_| desk.turn())).await
    }

    /// How it is with the way of this turn.
    pub fn standing(&self) -> Standing {
        self.inner.borrow().desk.standing()
    }

    /// Carries what is typed for as long as this turn lasts. When that is over, it lets go of all keys and ends. It can be
    /// dropped anywhere, such as when the cable is out, and begun again for the same turn.
    pub async fn serve(&self, turn: u32, wire: &mut dyn Wire) {
        let mut serving = Serving { typist: self, turn, step: Step::Waits, has_arrived: false, lamps: None };
        poll_fn(|cx| serving.poll(cx, wire)).await;
    }

    async fn until<T>(&self, mut look: impl FnMut(&mut Desk) -> Option<T>) -> T {
        poll_fn(|cx| self.poll(cx, |inner| look(&mut inner.desk))).await
    }

    fn poll<T>(&self, cx: &Context<'_>, look: impl FnOnce(&mut Inner<W>) -> Option<T>) -> Poll<T> {
        if let Some(found) = look(&mut self.inner.borrow_mut()) {
            return Poll::Ready(found);
        }
        self.bell.borrow_mut().register(cx.waker());
        Poll::Pending
    }

    fn change<T>(&self, change: impl FnOnce(&mut Desk) -> T) -> T {
        self.change_all(|inner| change(&mut inner.desk))
    }

    fn change_all<T>(&self, change: impl FnOnce(&mut Inner<W>) -> T) -> T {
        let result = change(&mut self.inner.borrow_mut());
        self.bell.borrow_mut().wake();
        result
    }
}

impl<W: Ways> Typist<W> {
    /// Lets go and leaves in time, and looks after the ways, for as long as the device is on.
    pub async fn run(&self) -> ! {
        loop {
            let (is_other, deadline, standing) = {
                let Inner { desk, ways } = &mut *self.inner.borrow_mut();
                let is_other = desk.settle(ways, now());
                (is_other, desk.deadline(now()), desk.standing())
            };
            if is_other {
                self.bell.borrow_mut().wake();
            }
            let time = async {
                match deadline {
                    Some(at) => Timer::at(Instant::from_millis(at)).await,
                    None => pending().await,
                }
            };
            let mut is_first = true;
            let news = poll_fn(|cx| {
                self.bell.borrow_mut().register(cx.waker());
                let changed = self.inner.borrow().ways.poll_changed(cx, standing);
                if mem::take(&mut is_first) { changed } else { Poll::Ready(()) }
            });
            select(news, time).await;
        }
    }
}

impl<W> Serving<'_, W> {
    fn poll(&mut self, cx: &mut Context<'_>, wire: &mut dyn Wire) -> Poll<()> {
        let (typist, turn) = (self.typist, self.turn);
        loop {
            typist.bell.borrow_mut().register(cx.waker());
            let has_turned = typist.inner.borrow().desk.turn() != turn;
            let is_here = wire.is_here(cx);
            match &mut self.step {
                // The turn comes first: after it the wire is for somebody else.
                Step::Waits if has_turned => return Poll::Ready(()),
                Step::Waits if is_here => self.step = Step::LetsGo { first: None, sent: 0, ends: false },
                Step::Waits => {
                    if !typist.inner.borrow_mut().desk.has_to_wake(turn) {
                        return Poll::Pending;
                    }
                    wire.wake();
                }
                Step::LetsGo { ends: true, .. } | Step::Settles if !is_here => return Poll::Ready(()),
                _ if !is_here => {
                    self.departs();
                    typist.change(|desk| desk.sleeps(turn, wire.is_asleep()));
                    self.step = Step::Waits;
                }
                Step::Leaves => return Poll::Pending,
                Step::LetsGo { first, sent, ends } => {
                    let report = match first {
                        Some(report) => *report,
                        None => NOTHING_DOWN[*sent](),
                    };
                    match wire.poll_send(cx, report) {
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Err(Gone)) => self.step = Step::Leaves,
                        Poll::Ready(Ok(())) => {
                            *sent += usize::from(first.take().is_none());
                            if *sent < NOTHING_DOWN.len() {
                                continue;
                            }
                            if *ends {
                                self.step = Step::Settles;
                                continue;
                            }
                            (self.step, self.lamps, self.has_arrived) = (Step::Carries(None), None, true);
                            typist.change(|desk| desk.arrived(turn, now()));
                        }
                    }
                }
                Step::Settles => return wire.poll_settle(cx),
                Step::Carries(next @ Some(_)) => {
                    let Some(report) = *next else { continue };
                    match wire.poll_send(cx, report) {
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Err(Gone)) => self.step = Step::Leaves,
                        Poll::Ready(Ok(())) => {
                            *next = None;
                            typist.change(|desk| desk.sent(turn));
                        }
                    }
                }
                Step::Carries(next) => {
                    *next = typist.inner.borrow_mut().desk.next(turn);
                    if has_turned {
                        self.step = Step::LetsGo { first: next.take(), sent: 0, ends: true };
                    } else if next.is_none() {
                        let lamps = wire.lamps(cx);
                        if lamps == self.lamps {
                            return Poll::Pending;
                        }
                        self.lamps = lamps;
                        if let Some(lamps) = lamps {
                            typist.change(|desk| desk.lit(turn, lamps));
                        }
                    }
                }
            }
        }
    }

    fn departs(&mut self) {
        if mem::take(&mut self.has_arrived) {
            self.typist.change(|desk| desk.departed(self.turn));
        }
    }
}

impl<W> Drop for Serving<'_, W> {
    fn drop(&mut self) {
        self.departs();
    }
}

impl<W: Ways> Keyboard for &Typist<W> {
    fn begin(&mut self, me: &Me, takes_over: bool) -> Result<(), NotReady> {
        self.change_all(|Inner { desk, ways }| desk.begin(ways, me, takes_over, now()))
    }

    fn poll_computer(&mut self, cx: &mut Context<'_>, known: Option<u64>) -> Poll<Option<u64>> {
        self.poll(cx, |inner| inner.desk.new_computer(known))
    }

    fn poll_send(&mut self, cx: &mut Context<'_>, report: &Report) -> Poll<Result<(), Gone>> {
        let was_asked = self.inner.borrow().desk.is_asked();
        let sent = self.poll(cx, |inner| inner.desk.send_for_script(report));
        if self.inner.borrow().desk.is_asked() && !was_asked {
            self.bell.borrow_mut().wake();
        }
        sent.map(|is_out| if is_out { Ok(()) } else { Err(Gone) })
    }

    fn called(&self) -> Name<19> {
        self.inner.borrow().desk.script_is_called()
    }

    fn lamps(&self) -> Option<Lamps> {
        self.inner.borrow().desk.script_lamps()
    }

    fn rest(&mut self) {
        self.change_all(|Inner { desk, ways }| desk.rest_script(ways, now()));
    }
}

impl<W: Ways> Computer for Typist<W> {
    fn join(&self, role: &Role, by: Asker) {
        self.change_all(|Inner { desk, ways }| desk.join(ways, role, by, now()));
    }

    fn now(&self) -> Option<State> {
        let inner = self.inner.borrow();
        inner.desk.state(&inner.ways)
    }

    fn poll_state(&self, cx: &mut Context<'_>, known: Option<State>) -> Poll<State> {
        self.poll(cx, |Inner { desk, ways }| desk.state(ways).filter(|state| Some(*state) != known))
    }

    fn poll_send(&self, cx: &mut Context<'_>, report: Report) -> Poll<Result<(), computer::Gone>> {
        let sent = self.poll(cx, |Inner { desk, .. }| {
            if desk.here_for(Owner::Remote).is_none() {
                return Some(Err(computer::Gone));
            }
            desk.put(report).then_some(Ok(()))
        });
        if let Poll::Ready(Ok(())) = sent {
            self.bell.borrow_mut().wake();
        }
        sent
    }

    fn wake(&self) {
        self.change(Desk::wake);
    }

    fn down(&self) -> Down {
        self.inner.borrow().desk.remote_has_down()
    }

    fn rest(&self) {
        self.change_all(|Inner { desk, ways }| desk.rest_remote(ways, now()));
    }

    fn called(&self, name: &str) -> Name<19> {
        self.inner.borrow().desk.remote_is_called(name)
    }
}

fn now() -> u64 {
    Instant::now().as_millis()
}
